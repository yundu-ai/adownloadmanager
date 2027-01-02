use adm_core::{TwoTierLimiter, format_error_chain};
use reqwest::Client;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, REFERER};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::time::Duration;
use tracing::warn;
use url::Url;

use super::{MediaPipelineError, PipelineControl};

fn is_cancelled(pctrl: Option<&PipelineControl>) -> bool {
    pctrl.is_some_and(PipelineControl::is_cancelled)
}

fn is_retryable_status(status: reqwest::StatusCode) -> bool {
    status.is_server_error()
        || status == reqwest::StatusCode::REQUEST_TIMEOUT
        || status == reqwest::StatusCode::TOO_MANY_REQUESTS
}

/// A cross-origin CDN may reject a Referer copied from the page that owns the manifest.
/// In that case it is safe to retry the request once without it.
fn cross_origin_referer_fallback(url: &str, headers: &HeaderMap) -> Option<HeaderMap> {
    let referer = headers.get(REFERER)?.to_str().ok()?;
    let target = Url::parse(url).ok()?;
    let source = Url::parse(referer).ok()?;
    let same_origin =
        target.scheme().eq_ignore_ascii_case(source.scheme())
            && target.host_str().zip(source.host_str()).is_some_and(
                |(target_host, source_host)| target_host.eq_ignore_ascii_case(source_host),
            )
            && target.port_or_known_default() == source.port_or_known_default();
    if same_origin {
        return None;
    }
    let mut fallback = headers.clone();
    fallback.remove(REFERER);
    Some(fallback)
}

pub(crate) async fn fetch_text_retry(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    retries: u32,
) -> Result<String, MediaPipelineError> {
    let fallback_headers = cross_origin_referer_fallback(url, headers);
    let mut omit_referer = false;
    let mut attempt = 0;
    loop {
        let request_headers = if omit_referer {
            fallback_headers.as_ref().unwrap_or(headers)
        } else {
            headers
        };
        match client
            .get(url)
            .headers(request_headers.clone())
            .send()
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status == reqwest::StatusCode::FORBIDDEN
                    && !omit_referer
                    && fallback_headers.is_some()
                {
                    omit_referer = true;
                    warn!(
                        url,
                        "manifest returned HTTP 403 with a cross-origin Referer; retrying without Referer"
                    );
                    continue;
                }
                match resp.error_for_status() {
                    Ok(ok_resp) => return Ok(ok_resp.text().await?),
                    Err(e) if attempt < retries && is_retryable_status(status) => {
                        attempt += 1;
                        warn!(url, attempt, error = %format_error_chain(&e), "retrying manifest fetch");
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            Err(e) if attempt < retries => {
                attempt += 1;
                warn!(url, attempt, error = %format_error_chain(&e), "retrying manifest fetch");
            }
            Err(e) => return Err(e.into()),
        }
        tokio::time::sleep(Duration::from_millis(250 * attempt as u64)).await;
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn fetch_bytes_retry(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    byte_range: Option<(u64, u64)>,
    max_retries: u32,
    live_bytes: Option<&Arc<AtomicU64>>,
    pctrl: Option<&PipelineControl>,
    rate_limiter: Option<&TwoTierLimiter>,
) -> Result<Vec<u8>, MediaPipelineError> {
    let fallback_headers = cross_origin_referer_fallback(url, headers);
    let mut omit_referer = false;
    let mut attempt = 0;
    loop {
        if is_cancelled(pctrl) {
            return Err(MediaPipelineError::Cancelled);
        }
        let request_headers = if omit_referer {
            fallback_headers.as_ref().unwrap_or(headers)
        } else {
            headers
        };
        let mut req = client.get(url).headers(request_headers.clone());
        if let Some((off, len)) = byte_range {
            req = req.header("Range", format!("bytes={}-{}", off, off + len - 1));
        }
        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                if status == reqwest::StatusCode::FORBIDDEN
                    && !omit_referer
                    && fallback_headers.is_some()
                {
                    omit_referer = true;
                    warn!(
                        url,
                        "segment returned HTTP 403 with a cross-origin Referer; retrying once without Referer"
                    );
                    continue;
                }
                match resp.error_for_status() {
                    Ok(mut ok) => {
                        let mut buf = Vec::new();
                        let mut read_err = None;
                        while let Some(chunk_res) = ok.chunk().await.transpose() {
                            if is_cancelled(pctrl) {
                                return Err(MediaPipelineError::Cancelled);
                            }
                            match chunk_res {
                                Ok(chunk) => {
                                    if let Some(limiter) = rate_limiter {
                                        limiter.acquire(chunk.len()).await;
                                    }
                                    if is_cancelled(pctrl) {
                                        return Err(MediaPipelineError::Cancelled);
                                    }
                                    if let Some(counter) = live_bytes {
                                        counter.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                                    }
                                    buf.extend_from_slice(&chunk);
                                }
                                Err(e) => {
                                    read_err = Some(e);
                                    break;
                                }
                            }
                        }
                        match read_err {
                            None => return Ok(buf),
                            Some(e) if attempt < max_retries => {
                                attempt += 1;
                                warn!(url, attempt, error = %format_error_chain(&e), "retrying segment stream");
                            }
                            Some(e) => return Err(e.into()),
                        }
                    }
                    Err(e) if attempt < max_retries && is_retryable_status(status) => {
                        attempt += 1;
                        warn!(url, attempt, error = %format_error_chain(&e), "retrying segment HTTP status");
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            Err(e) if attempt < max_retries => {
                attempt += 1;
                warn!(url, attempt, error = %format_error_chain(&e), "retrying segment connect");
            }
            Err(e) => return Err(e.into()),
        }
        if is_cancelled(pctrl) {
            return Err(MediaPipelineError::Cancelled);
        }
        tokio::time::sleep(Duration::from_millis(250 * attempt as u64)).await;
    }
}

pub(crate) fn build_headers(map: &HashMap<String, String>) -> HeaderMap {
    let mut out = HeaderMap::new();
    for (k, v) in map {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            out.insert(name, val);
        }
    }
    out
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
