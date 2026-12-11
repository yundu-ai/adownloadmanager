//! HTTP Authentication support: Basic, Digest (RFC 7616 MD5 / SHA-256 + UTF-8),
//! and NTLM (NTLMv2) for both origin (`401`) and HTTP proxy (`407`) challenges.

pub mod crypto;
pub mod digest;
mod negotiate;
pub mod ntlm;

use reqwest::header::{HeaderMap, HeaderName, PROXY_AUTHENTICATE, WWW_AUTHENTICATE};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};
use url::Url;

use crypto::base64_encode;
use digest::DigestChallenge;
pub use negotiate::{send_with_auth, send_with_auth_and_proxy};

static DIGEST_NC_COUNTER: AtomicU32 = AtomicU32::new(1);

/// Credentials used to answer HTTP `401` / `407` challenges (Basic, Digest, NTLM).
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HttpAuth {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub domain: Option<String>,
}

impl fmt::Debug for HttpAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpAuth")
            .field("username", &self.username)
            .field(
                "password",
                &if self.password.is_empty() {
                    ""
                } else {
                    "[REDACTED]"
                },
            )
            .field("domain", &self.domain)
            .finish()
    }
}

impl HttpAuth {
    pub fn new(username: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            username: username.into(),
            password: password.into(),
            domain: None,
        }
    }

    pub fn with_domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }

    /// Extract percent-decoded credentials embedded in a URL (`http://user:pass@host/path`), if present.
    pub fn from_url(url: &Url) -> Option<Self> {
        let user = url.username();
        if user.is_empty() && url.password().is_none() {
            return None;
        }
        Some(Self {
            username: percent_decode_str(user),
            password: url.password().map(percent_decode_str).unwrap_or_default(),
            domain: None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthChallenge {
    Basic { realm: Option<String> },
    Digest(DigestChallenge),
    Ntlm { type2_token: Option<String> },
}

/// Build an `Authorization` / `Proxy-Authorization` `Basic <base64>` header value.
pub fn build_basic_header(username: &str, password: &str) -> String {
    let creds = format!("{username}:{password}");
    format!("Basic {}", base64_encode(creds.as_bytes()))
}

/// Parse all challenge values from a specific authenticate header (`WWW-Authenticate` or `Proxy-Authenticate`).
pub fn parse_authenticate_headers(headers: &HeaderMap, name: &HeaderName) -> Vec<AuthChallenge> {
    let mut challenges = Vec::new();
    for val in headers.get_all(name) {
        let Ok(raw) = val.to_str() else {
            continue;
        };
        if let Some(ch) = parse_authenticate_value(raw) {
            challenges.push(ch);
        }
    }
    challenges
}

/// Parse a single raw `WWW-Authenticate` / `Proxy-Authenticate` header value.
pub fn parse_authenticate_value(raw: &str) -> Option<AuthChallenge> {
    let trimmed = raw.trim();
    if let Some(rest) = strip_scheme_ci(trimmed, "digest") {
        DigestChallenge::parse(rest).ok().map(AuthChallenge::Digest)
    } else if let Some(rest) = strip_scheme_ci(trimmed, "ntlm") {
        let tok = rest.trim();
        Some(AuthChallenge::Ntlm {
            type2_token: (!tok.is_empty()).then(|| tok.to_string()),
        })
    } else if let Some(rest) = strip_scheme_ci(trimmed, "basic") {
        let params = digest::parse_auth_params(rest);
        Some(AuthChallenge::Basic {
            realm: params.get("realm").cloned(),
        })
    } else {
        None
    }
}

/// Parse all `WWW-Authenticate` header values from a 401 response.
pub fn parse_www_authenticate(headers: &HeaderMap) -> Vec<AuthChallenge> {
    parse_authenticate_headers(headers, &WWW_AUTHENTICATE)
}

/// Parse all `Proxy-Authenticate` header values from a 407 response.
pub fn parse_proxy_authenticate(headers: &HeaderMap) -> Vec<AuthChallenge> {
    parse_authenticate_headers(headers, &PROXY_AUTHENTICATE)
}

fn strip_scheme_ci<'a>(input: &'a str, scheme: &str) -> Option<&'a str> {
    if input.len() < scheme.len() {
        return None;
    }
    let (head, tail) = input.split_at(scheme.len());
    if !head.eq_ignore_ascii_case(scheme) {
        return None;
    }
    if tail.is_empty() {
        return Some("");
    }
    if tail.starts_with(char::is_whitespace) {
        Some(tail.trim_start())
    } else {
        None
    }
}

pub(crate) fn next_digest_nc() -> u32 {
    DIGEST_NC_COUNTER.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn generate_cnonce() -> String {
    let u = uuid::Uuid::new_v4();
    crypto::hex_lower(&u.as_bytes()[..8])
}

pub(crate) fn generate_client_challenge() -> [u8; 8] {
    let u = uuid::Uuid::new_v4();
    let mut out = [0u8; 8];
    out.copy_from_slice(&u.as_bytes()[..8]);
    out
}

pub fn percent_decode_str(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_digit(bytes[i + 1]), hex_digit(bytes[i + 2])) {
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

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn parses_multiple_www_and_proxy_authenticate_headers() {
        let mut hdrs = HeaderMap::new();
        hdrs.append(WWW_AUTHENTICATE, HeaderValue::from_static("NTLM"));
        hdrs.append(
            WWW_AUTHENTICATE,
            HeaderValue::from_static(r#"Basic realm="Private""#),
        );
        hdrs.append(
            WWW_AUTHENTICATE,
            HeaderValue::from_static(r#"Digest realm="api", nonce="abc123", qop="auth""#),
        );

        let parsed = parse_www_authenticate(&hdrs);
        assert_eq!(parsed.len(), 3);
        assert!(matches!(parsed[0], AuthChallenge::Ntlm { type2_token: None }));
        assert!(matches!(parsed[1], AuthChallenge::Basic { .. }));
        assert!(matches!(parsed[2], AuthChallenge::Digest(_)));

        let mut phdrs = HeaderMap::new();
        phdrs.append(
            PROXY_AUTHENTICATE,
            HeaderValue::from_static(r#"Digest realm="corp-proxy", nonce="p123", qop="auth""#),
        );
        phdrs.append(PROXY_AUTHENTICATE, HeaderValue::from_static("NTLM"));
        let pp = parse_proxy_authenticate(&phdrs);
        assert_eq!(pp.len(), 2);
        assert!(matches!(pp[0], AuthChallenge::Digest(_)));
        assert!(matches!(pp[1], AuthChallenge::Ntlm { type2_token: None }));
    }
}
