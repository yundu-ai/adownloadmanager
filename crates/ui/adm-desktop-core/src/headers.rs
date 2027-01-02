//! HTTP custom header parsing, formatting, and RFC 4648 Basic Auth encoding helpers.

use std::collections::HashMap;

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encode raw bytes as standard padded RFC 4648 Base64.
pub fn encode_base64(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Build an HTTP `Basic` Authorization header value for `username:password`.
pub fn encode_basic_auth(username: &str, password: &str) -> String {
    let raw = format!("{username}:{password}");
    format!("Basic {}", encode_base64(raw.as_bytes()))
}

/// Parse multiline `Header-Name: Value` text into a `HashMap<String, String>`.
/// Ignores blank lines, `#` comments, and lines missing a non-empty header name.
pub fn parse_custom_headers(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((name, value)) = trimmed.split_once(':') else {
            continue;
        };
        let key = name.trim();
        if key.is_empty() {
            continue;
        }
        out.insert(key.to_string(), value.trim().to_string());
    }
    out
}

/// Serialize a header map deterministically as sorted `Key: Value` lines.
pub fn format_custom_headers(headers: &HashMap<String, String>) -> String {
    let mut pairs: Vec<(&String, &String)> = headers.iter().collect();
    pairs.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
    pairs
        .into_iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Combine multiline custom headers, optional Referer, and optional Basic Auth credentials.
pub fn build_request_headers(
    custom_raw: &str,
    referer: &str,
    username: &str,
    password: &str,
) -> HashMap<String, String> {
    let mut headers = parse_custom_headers(custom_raw);
    let trimmed_ref = referer.trim();
    if !trimmed_ref.is_empty() {
        headers.retain(|k, _| !k.eq_ignore_ascii_case("referer"));
        headers.insert("Referer".to_string(), trimmed_ref.to_string());
    }
    let trimmed_user = username.trim();
    if !trimmed_user.is_empty() || !password.is_empty() {
        headers.retain(|k, _| !k.eq_ignore_ascii_case("authorization"));
        headers.insert(
            "Authorization".to_string(),
            encode_basic_auth(trimmed_user, password),
        );
    }
    headers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_rfc4648_base64_and_basic_auth_headers() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(
            encode_basic_auth("Aladdin", "open sesame"),
            "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
        );
    }

    #[test]
    fn parses_formats_and_combines_custom_http_headers() {
        let raw = r#"
# comment line
User-Agent: ADM/2.0
X-Custom: val:with:colons
invalid-no-colon
: empty-key
Accept-Language: zh-CN,zh;q=0.9
"#;
        let parsed = parse_custom_headers(raw);
        assert_eq!(parsed.len(), 3);
        assert_eq!(
            parsed.get("User-Agent").map(String::as_str),
            Some("ADM/2.0")
        );
        assert_eq!(
            parsed.get("X-Custom").map(String::as_str),
            Some("val:with:colons")
        );
        assert_eq!(
            parsed.get("Accept-Language").map(String::as_str),
            Some("zh-CN,zh;q=0.9")
        );

        let serialized = format_custom_headers(&parsed);
        assert_eq!(
            serialized,
            "Accept-Language: zh-CN,zh;q=0.9\nUser-Agent: ADM/2.0\nX-Custom: val:with:colons"
        );

        let combined = build_request_headers(
            "User-Agent: Test\nreferer: https://old.example/",
            "https://new.example/page",
            "alice",
            "secret",
        );
        assert_eq!(
            combined.get("Referer").map(String::as_str),
            Some("https://new.example/page")
        );
        assert_eq!(
            combined.get("Authorization").map(String::as_str),
            Some("Basic YWxpY2U6c2VjcmV0")
        );
        assert_eq!(combined.get("User-Agent").map(String::as_str), Some("Test"));
    }
}
