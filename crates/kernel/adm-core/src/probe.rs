use bytes::Bytes;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, CONTENT_DISPOSITION, CONTENT_LENGTH,
    CONTENT_RANGE, CONTENT_TYPE, ETAG, LAST_MODIFIED, RANGE, RETRY_AFTER,
};
use reqwest::{Client, Method, Response, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::time::Duration;
use url::Url;

use crate::auth::HttpAuth;
use crate::congestion::AdaptiveCongestionController;
use crate::cookie_jar::TaskCookieJar;
use crate::error::{AdmError, Result};
use crate::rate_limiter::DownloadControl;
pub use crate::redirect::{send_with_redirects_and_cookies, MAX_REDIRECTS};

/// Metadata discovered from probing a remote URL before launching workers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeInfo {
    pub final_url: String,
    pub total_size: Option<u64>,
    pub supports_range: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub content_type: Option<String>,
    pub suggested_filename: String,
    /// Negotiated transport protocol label (e.g. `HTTP/2`, `HTTP/1.1`, `FTP`).
    #[serde(default)]
    pub protocol: Option<String>,
}

/// Probe result together with an optional open `200 OK` response stream so non-Range
/// downloads (especially single-use POST form submissions) do not re-submit the request.
pub struct ProbeOutcome {
    pub info: ProbeInfo,
    pub single_stream_response: Option<Response>,
}

impl ProbeInfo {
    /// Validator suitable for HTTP `If-Range` header (prefers strong ETag, falls back to Last-Modified).
    pub fn if_range_validator(&self) -> Option<&str> {
        self.if_range_validator_with_options(false)
    }

    /// Validator suitable for HTTP `If-Range` header.
    /// When `ignore_mtime` is true, omits the `Last-Modified` fallback and only emits a strong `ETag`.
    pub fn if_range_validator_with_options(&self, ignore_mtime: bool) -> Option<&str> {
        if let Some(etag) = self.etag.as_deref() {
            // RFC 9110 §13.1.5: weak ETags (W/...) cannot be used in If-Range.
            if !etag.trim_start().starts_with("W/") {
                return Some(etag);
            }
        }
        if ignore_mtime {
            None
        } else {
            self.last_modified.as_deref()
        }
    }

    /// Compact single-line probe summary for Workbench telemetry bars.
    pub fn probe_summary(&self) -> String {
        if self.supports_range {
            if self.etag.as_deref().is_some_and(|e| !e.trim().is_empty()) {
                "206 Partial Content (ETag verified)".to_string()
            } else if self
                .last_modified
                .as_deref()
                .is_some_and(|m| !m.trim().is_empty())
            {
                "206 Partial Content (Last-Modified verified)".to_string()
            } else {
                "206 Partial Content".to_string()
            }
        } else {
            "200 OK (single stream)".to_string()
        }
    }
}

fn format_http_version(version: reqwest::Version) -> String {
    match version {
        reqwest::Version::HTTP_09 => "HTTP/0.9".to_string(),
        reqwest::Version::HTTP_10 => "HTTP/1.0".to_string(),
        reqwest::Version::HTTP_11 => "HTTP/1.1".to_string(),
        reqwest::Version::HTTP_2 => "HTTP/2".to_string(),
        reqwest::Version::HTTP_3 => "HTTP/3".to_string(),
        _ => "HTTP".to_string(),
    }
}

/// Probe a URL using `GET` + `Range: bytes=0-0` + `Accept-Encoding: identity`.
pub async fn probe_url(client: &Client, url: &str, extra_headers: &HeaderMap) -> Result<ProbeInfo> {
    let outcome = probe_request(client, url, &Method::GET, None, extra_headers, None, None).await?;
    Ok(outcome.info)
}

/// Probe a URL with arbitrary HTTP method (e.g. `GET` or `POST`), optional body, and HTTP auth.
///
/// If the server ignores `Range: bytes=0-0` and returns `200 OK`, the live response is retained in
/// `ProbeOutcome.single_stream_response` so single-stream downloads consume it directly without
/// re-POSTing form data.
pub async fn probe_request(
    client: &Client,
    url: &str,
    method: &Method,
    body: Option<&Bytes>,
    extra_headers: &HeaderMap,
    auth: Option<&HttpAuth>,
    timeout: Option<Duration>,
) -> Result<ProbeOutcome> {
    probe_request_with_proxy_auth(client, url, method, body, extra_headers, auth, None, None, timeout)
        .await
}

/// Probe a URL supporting both origin `401` and HTTP proxy `407` authentication.
#[allow(clippy::too_many_arguments)]
pub async fn probe_request_with_proxy_auth(
    client: &Client,
    url: &str,
    method: &Method,
    body: Option<&Bytes>,
    extra_headers: &HeaderMap,
    auth: Option<&HttpAuth>,
    proxy_auth: Option<&HttpAuth>,
    proxy_url_no_auth: Option<&str>,
    timeout: Option<Duration>,
) -> Result<ProbeOutcome> {
    probe_request_with_options(
        client,
        url,
        method,
        body,
        extra_headers,
        auth,
        proxy_auth,
        proxy_url_no_auth,
        timeout,
        None,
        None,
        None,
    )
    .await
}

/// Full-featured probe supporting origin/proxy auth, task-isolated redirect cookies, and
/// adaptive HTTP 429 + `Retry-After` backoff.
#[allow(clippy::too_many_arguments)]
pub async fn probe_request_with_options(
    client: &Client,
    url: &str,
    method: &Method,
    body: Option<&Bytes>,
    extra_headers: &HeaderMap,
    auth: Option<&HttpAuth>,
    proxy_auth: Option<&HttpAuth>,
    proxy_url_no_auth: Option<&str>,
    timeout: Option<Duration>,
    cookie_jar: Option<&TaskCookieJar>,
    congestion: Option<&AdaptiveCongestionController>,
    control: Option<&DownloadControl>,
) -> Result<ProbeOutcome> {
    let parsed = Url::parse(url)?;
    let mut headers = extra_headers.clone();
    headers.insert(RANGE, HeaderValue::from_static("bytes=0-0"));
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));

    let (mut final_url_parsed, mut resp) = loop {
        if let Some(ctrl) = control {
            if ctrl.is_cancelled() {
                return Err(AdmError::Cancelled);
            }
        }
        let (resolved_url, r) = send_with_redirects_and_cookies(
            client,
            method,
            parsed.as_str(),
            &headers,
            body,
            auth,
            proxy_auth,
            proxy_url_no_auth,
            timeout,
            cookie_jar,
        )
        .await?;
        if r.status() == StatusCode::TOO_MANY_REQUESTS {
            if let Some(ctl) = congestion {
                // During single-connection initial probe, only retry internally when the server
                // explicitly asks us to back off via `Retry-After`; bare 429 without `Retry-After`
                // bubbles up so the Download Queue's retry/max_retries policy stays authoritative.
                let ra = r
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                if let Some(ra_val) = ra {
                    drop(r);
                    let delay = ctl.on_rate_limited(Some(&ra_val), resolved_url.as_str())?;
                    if let Some(ctrl) = control {
                        ctl.wait_if_backed_off(ctrl).await?;
                    } else {
                        tokio::time::sleep(delay).await;
                    }
                    continue;
                }
            }
        }
        break (resolved_url, r);
    };
    let mut status = resp.status();
    let mut final_url = final_url_parsed.to_string();

    // Some POST endpoints reject Range headers with 416/501; gracefully retry without Range.
    if *method != Method::GET
        && (status == StatusCode::RANGE_NOT_SATISFIABLE || status == StatusCode::NOT_IMPLEMENTED)
    {
        let total = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total);
        if total != Some(0) {
            drop(resp);
            let mut plain_headers = extra_headers.clone();
            plain_headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
            let (resolved_url, r) = send_with_redirects_and_cookies(
                client,
                method,
                parsed.as_str(),
                &plain_headers,
                body,
                auth,
                proxy_auth,
                proxy_url_no_auth,
                timeout,
                cookie_jar,
            )
            .await?;
            resp = r;
            final_url_parsed = resolved_url;
            status = resp.status();
            final_url = final_url_parsed.to_string();
        }
    }

    if !status.is_success() && status != StatusCode::PARTIAL_CONTENT {
        // Some servers return 416 Range Not Satisfiable for empty (0-byte) files.
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            let total = resp
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total);
            if total == Some(0) {
                return Ok(ProbeOutcome {
                    info: ProbeInfo {
                        suggested_filename: infer_filename(resp.headers(), &final_url_parsed),
                        final_url,
                        total_size: Some(0),
                        supports_range: false,
                        etag: header_string(resp.headers(), &ETAG),
                        last_modified: header_string(resp.headers(), &LAST_MODIFIED),
                        content_type: header_string(resp.headers(), &CONTENT_TYPE),
                        protocol: Some(format_http_version(resp.version())),
                    },
                    single_stream_response: None,
                });
            }
        }
        return Err(AdmError::HttpStatus {
            status: status.as_u16(),
            url: final_url,
        });
    }

    let protocol = Some(format_http_version(resp.version()));
    let resp_headers = resp.headers();
    let supports_range = status == StatusCode::PARTIAL_CONTENT;
    let total_size = if supports_range {
        resp_headers
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total)
    } else {
        resp_headers
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
    };

    let info = ProbeInfo {
        suggested_filename: infer_filename(resp_headers, &final_url_parsed),
        final_url,
        total_size,
        supports_range,
        etag: header_string(resp_headers, &ETAG),
        last_modified: header_string(resp_headers, &LAST_MODIFIED),
        content_type: header_string(resp_headers, &CONTENT_TYPE),
        protocol,
    };

    if supports_range || total_size == Some(0) {
        drop(resp);
        Ok(ProbeOutcome {
            info,
            single_stream_response: None,
        })
    } else {
        Ok(ProbeOutcome {
            info,
            single_stream_response: Some(resp),
        })
    }
}

fn header_string(headers: &HeaderMap, name: &HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Parses total size from `Content-Range: bytes 0-0/12345` or `bytes */0`.
pub fn parse_content_range_total(header: &str) -> Option<u64> {
    let (_, total_part) = header.split_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

/// Extracts filename from `Content-Disposition` (supporting RFC 5987 `filename*=` and `filename=`)
/// or falls back to the URL path segment.
pub fn infer_filename(headers: &HeaderMap, url: &Url) -> String {
    if let Some(cd) = headers.get(CONTENT_DISPOSITION).and_then(|v| v.to_str().ok()) {
        if let Some(name) = parse_content_disposition_filename(cd) {
            let clean = sanitize_filename(&name);
            if !clean.is_empty() {
                return clean;
            }
        }
    }

    if let Some(seg) = url.path_segments().and_then(|mut s| s.next_back()) {
        let decoded = percent_decode(seg);
        let clean = sanitize_filename(&decoded);
        if !clean.is_empty() {
            return clean;
        }
    }

    "download.bin".to_string()
}

pub fn parse_content_disposition_filename(cd: &str) -> Option<String> {
    let mut fallback = None;
    for part in cd.split(';').skip(1) {
        let trimmed = part.trim();
        let (key, val) = match trimmed.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        let key_lower = key.trim().to_ascii_lowercase();
        let val = val.trim().trim_matches('"');
        if key_lower == "filename*" {
            // Format: charset'language'percent-encoded-value (e.g., UTF-8''hello%20world.zip)
            if let Some((_, encoded)) = val.rsplit_once('\'') {
                return Some(percent_decode(encoded));
            }
            return Some(percent_decode(val));
        } else if key_lower == "filename" {
            fallback = Some(val.to_string());
        }
    }
    fallback
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn sanitize_filename(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .trim();
    base.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect::<String>()
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_content_range_and_disposition() {
        assert_eq!(parse_content_range_total("bytes 0-0/1048576"), Some(1048576));
        assert_eq!(parse_content_range_total("bytes 0-0/*"), None);
        assert_eq!(
            parse_content_disposition_filename(
                r#"attachment; filename="fallback.zip"; filename*=UTF-8''%E6%B5%8B%E8%AF%95%20file.zip"#
            ),
            Some("测试 file.zip".to_string())
        );
        assert_eq!(
            parse_content_disposition_filename(r#"attachment; filename="report.pdf""#),
            Some("report.pdf".to_string())
        );
    }
}
