use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, CONTENT_DISPOSITION, CONTENT_LENGTH,
    CONTENT_RANGE, CONTENT_TYPE, ETAG, LAST_MODIFIED, RANGE,
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{AdmError, Result};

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
}

impl ProbeInfo {
    /// Validator suitable for HTTP `If-Range` header (prefers strong ETag, falls back to Last-Modified).
    pub fn if_range_validator(&self) -> Option<&str> {
        if let Some(etag) = self.etag.as_deref() {
            // RFC 9110 §13.1.5: weak ETags (W/...) cannot be used in If-Range.
            if !etag.trim_start().starts_with("W/") {
                return Some(etag);
            }
        }
        self.last_modified.as_deref()
    }
}

/// Probe a URL using `GET` + `Range: bytes=0-0` + `Accept-Encoding: identity`.
///
/// Using a 1-byte Range GET instead of HEAD is a deliberate download-manager technique
/// (used by IDM and aria2): many CDNs, signed S3/GCS URLs, and PHP/dynamic scripts
/// reject `HEAD` or omit `Accept-Ranges`, whereas `Range: bytes=0-0` conclusively proves
/// 206 Partial Content support and returns the exact raw `Content-Range` total length.
pub async fn probe_url(client: &Client, url: &str, extra_headers: &HeaderMap) -> Result<ProbeInfo> {
    let parsed = Url::parse(url)?;
    let mut headers = extra_headers.clone();
    headers.insert(RANGE, HeaderValue::from_static("bytes=0-0"));
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));

    let resp = client.get(parsed.as_str()).headers(headers).send().await?;
    let status = resp.status();
    let final_url = resp.url().to_string();

    if !status.is_success() && status != StatusCode::PARTIAL_CONTENT {
        // Some servers return 416 Range Not Satisfiable for empty (0-byte) files.
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            let total = resp
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total);
            if total == Some(0) {
                return Ok(ProbeInfo {
                    suggested_filename: infer_filename(resp.headers(), resp.url()),
                    final_url,
                    total_size: Some(0),
                    supports_range: false,
                    etag: header_string(resp.headers(), &ETAG),
                    last_modified: header_string(resp.headers(), &LAST_MODIFIED),
                    content_type: header_string(resp.headers(), &CONTENT_TYPE),
                });
            }
        }
        return Err(AdmError::HttpStatus {
            status: status.as_u16(),
            url: final_url,
        });
    }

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
        suggested_filename: infer_filename(resp_headers, resp.url()),
        final_url,
        total_size,
        supports_range,
        etag: header_string(resp_headers, &ETAG),
        last_modified: header_string(resp_headers, &LAST_MODIFIED),
        content_type: header_string(resp_headers, &CONTENT_TYPE),
    };

    // Drop response immediately without downloading full body if server ignored Range and returned 200.
    drop(resp);
    Ok(info)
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
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f' => '_',
            _ => c,
        })
        .collect::<String>()
        .trim_matches('.')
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
