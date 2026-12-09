use adm_core::{format_error_chain, TwoTierLimiter};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::Client;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::time::Duration;
use tracing::warn;

use super::MediaPipelineError;

fn is_cancelled(flag: Option<&Arc<AtomicBool>>) -> bool {
    flag.is_some_and(|f| f.load(Ordering::SeqCst))
}

fn is_retryable_status(status: reqwest::StatusCode) -> bool {
    status.is_server_error()
        || status == reqwest::StatusCode::REQUEST_TIMEOUT
        || status == reqwest::StatusCode::TOO_MANY_REQUESTS
}

pub(crate) async fn fetch_text_retry(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    retries: u32,
) -> Result<String, MediaPipelineError> {
    let mut attempt = 0;
    loop {
        match client.get(url).headers(headers.clone()).send().await {
            Ok(resp) => {
                let status = resp.status();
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
    cancel_flag: Option<&Arc<AtomicBool>>,
    rate_limiter: Option<&TwoTierLimiter>,
) -> Result<Vec<u8>, MediaPipelineError> {
    let mut attempt = 0;
    loop {
        if is_cancelled(cancel_flag) {
            return Err(MediaPipelineError::Cancelled);
        }
        let mut req = client.get(url).headers(headers.clone());
        if let Some((off, len)) = byte_range {
            req = req.header("Range", format!("bytes={}-{}", off, off + len - 1));
        }
        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                match resp.error_for_status() {
                    Ok(mut ok) => {
                        let mut buf = Vec::new();
                        let mut read_err = None;
                        while let Some(chunk_res) = ok.chunk().await.transpose() {
                            if is_cancelled(cancel_flag) {
                                return Err(MediaPipelineError::Cancelled);
                            }
                            match chunk_res {
                                Ok(chunk) => {
                                    if let Some(limiter) = rate_limiter {
                                        limiter.acquire(chunk.len()).await;
                                    }
                                    if is_cancelled(cancel_flag) {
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
        if is_cancelled(cancel_flag) {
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

pub(crate) fn make_temp_work_dir(output_path: &Path) -> std::io::Result<PathBuf> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let dir = std::env::temp_dir().join(format!(
        "adm_media_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
