//! HTTP Authentication support: Basic, Digest (RFC 7616 MD5 / SHA-256), and NTLM (NTLMv2).

pub mod crypto;
pub mod digest;
pub mod ntlm;

use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, WWW_AUTHENTICATE};
use reqwest::{Client, Method, Response, StatusCode};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::time::Duration;
use url::Url;

use crate::error::{AdmError, Result};
use crypto::base64_encode;
use digest::DigestChallenge;
use ntlm::{build_ntlm_type1, build_ntlm_type3, current_windows_filetime, parse_ntlm_type2};

static DIGEST_NC_COUNTER: AtomicU32 = AtomicU32::new(1);

/// Credentials used to answer HTTP `401 Unauthorized` challenges (Basic, Digest, NTLM).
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

    /// Extract credentials embedded in a URL (`http://user:pass@host/path`), if present.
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

/// Build an `Authorization: Basic <base64>` header value.
pub fn build_basic_header(username: &str, password: &str) -> String {
    let creds = format!("{username}:{password}");
    format!("Basic {}", base64_encode(creds.as_bytes()))
}

/// Parse all `WWW-Authenticate` header values from a 401 response.
pub fn parse_www_authenticate(headers: &HeaderMap) -> Vec<AuthChallenge> {
    let mut challenges = Vec::new();
    for val in headers.get_all(WWW_AUTHENTICATE) {
        let Ok(raw) = val.to_str() else {
            continue;
        };
        let trimmed = raw.trim();
        if let Some(rest) = strip_scheme_ci(trimmed, "digest") {
            if let Ok(dc) = DigestChallenge::parse(rest) {
                challenges.push(AuthChallenge::Digest(dc));
            }
        } else if let Some(rest) = strip_scheme_ci(trimmed, "ntlm") {
            let tok = rest.trim();
            challenges.push(AuthChallenge::Ntlm {
                type2_token: (!tok.is_empty()).then(|| tok.to_string()),
            });
        } else if let Some(rest) = strip_scheme_ci(trimmed, "basic") {
            let params = digest::parse_auth_params(rest);
            challenges.push(AuthChallenge::Basic {
                realm: params.get("realm").cloned(),
            });
        }
    }
    challenges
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

fn request_uri_for_digest(url: &str) -> String {
    match Url::parse(url) {
        Ok(u) => match u.query() {
            Some(q) => format!("{}?{q}", u.path()),
            None => u.path().to_string(),
        },
        Err(_) => "/".to_string(),
    }
}

/// Send an HTTP request and automatically negotiate `401 Unauthorized` (Digest, NTLM, Basic)
/// when credentials are provided via `auth` or embedded in `url`.
pub async fn send_with_auth(
    client: &Client,
    method: &Method,
    url: &str,
    headers: &HeaderMap,
    body: Option<&Bytes>,
    auth: Option<&HttpAuth>,
    header_timeout: Option<Duration>,
) -> Result<Response> {
    let url_auth = Url::parse(url).ok().and_then(|u| HttpAuth::from_url(&u));
    let effective_auth = auth.or(url_auth.as_ref());

    let resp = send_once(client, method, url, headers, body, None, header_timeout).await?;
    if resp.status() != StatusCode::UNAUTHORIZED {
        return Ok(resp);
    }
    let Some(creds) = effective_auth else {
        return Ok(resp);
    };

    let challenges = parse_www_authenticate(resp.headers());
    if challenges.is_empty() {
        return Ok(resp);
    }
    // Drain 401 body so HTTP/1.1 keep-alive connections remain reusable (critical for NTLM).
    let _ = resp.bytes().await;

    // 1. Prefer Digest (RFC 7616) if advertised
    if let Some(AuthChallenge::Digest(dc)) = challenges
        .iter()
        .find(|c| matches!(c, AuthChallenge::Digest(_)))
    {
        let nc = DIGEST_NC_COUNTER.fetch_add(1, Ordering::Relaxed);
        let cnonce = generate_cnonce();
        let uri = request_uri_for_digest(url);
        let auth_hdr = dc.build_authorization(
            &creds.username,
            &creds.password,
            method.as_str(),
            &uri,
            nc,
            &cnonce,
        )?;
        return send_once(
            client,
            method,
            url,
            headers,
            body,
            Some(&auth_hdr),
            header_timeout,
        )
        .await;
    }

    // 2. NTLM 3-way handshake: Type-1 -> 401 Type-2 -> Type-3
    if let Some(AuthChallenge::Ntlm { type2_token }) = challenges
        .iter()
        .find(|c| matches!(c, AuthChallenge::Ntlm { .. }))
    {
        let t2_token = if let Some(tok) = type2_token {
            tok.clone()
        } else {
            let t1 = build_ntlm_type1();
            let resp2 = send_once(
                client,
                method,
                url,
                headers,
                body,
                Some(&t1),
                header_timeout,
            )
            .await?;
            if resp2.status() != StatusCode::UNAUTHORIZED {
                return Ok(resp2);
            }
            let ch2 = parse_www_authenticate(resp2.headers());
            let _ = resp2.bytes().await;
            match ch2.into_iter().find_map(|c| match c {
                AuthChallenge::Ntlm { type2_token } => type2_token,
                _ => None,
            }) {
                Some(tok) => tok,
                None => {
                    return Err(AdmError::Protocol(
                        "NTLM server did not return Type-2 challenge".into(),
                    ))
                }
            }
        };

        let parsed = parse_ntlm_type2(&t2_token)?;
        let client_chal = generate_client_challenge();
        let t3 = build_ntlm_type3(
            &parsed,
            &creds.username,
            &creds.password,
            creds.domain.as_deref(),
            "ADM-CLIENT",
            client_chal,
            current_windows_filetime(),
        );
        return send_once(
            client,
            method,
            url,
            headers,
            body,
            Some(&t3),
            header_timeout,
        )
        .await;
    }

    // 3. Fallback to HTTP Basic
    if challenges
        .iter()
        .any(|c| matches!(c, AuthChallenge::Basic { .. }))
    {
        let auth_hdr = build_basic_header(&creds.username, &creds.password);
        return send_once(
            client,
            method,
            url,
            headers,
            body,
            Some(&auth_hdr),
            header_timeout,
        )
        .await;
    }

    Err(AdmError::HttpStatus {
        status: StatusCode::UNAUTHORIZED.as_u16(),
        url: url.to_string(),
    })
}

async fn send_once(
    client: &Client,
    method: &Method,
    url: &str,
    headers: &HeaderMap,
    body: Option<&Bytes>,
    authorization: Option<&str>,
    header_timeout: Option<Duration>,
) -> Result<Response> {
    let mut hdrs = headers.clone();
    if let Some(auth_val) = authorization {
        let hv = HeaderValue::from_str(auth_val)
            .map_err(|e| AdmError::Protocol(format!("invalid Authorization header: {e}")))?;
        hdrs.insert(AUTHORIZATION, hv);
    }

    let mut req = client.request(method.clone(), url).headers(hdrs);
    if let Some(b) = body {
        req = req.body(b.clone());
    }

    if let Some(dur) = header_timeout {
        match tokio::time::timeout(dur, req.send()).await {
            Ok(res) => Ok(res?),
            Err(_) => Err(AdmError::Stalled {
                segment_id: 0,
                timeout_ms: dur.as_millis() as u64,
            }),
        }
    } else {
        Ok(req.send().await?)
    }
}

fn generate_cnonce() -> String {
    let u = uuid::Uuid::new_v4();
    crypto::hex_lower(&u.as_bytes()[..8])
}

fn generate_client_challenge() -> [u8; 8] {
    let u = uuid::Uuid::new_v4();
    let mut out = [0u8; 8];
    out.copy_from_slice(&u.as_bytes()[..8]);
    out
}

fn percent_decode_str(input: &str) -> String {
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

    #[test]
    fn parses_multiple_www_authenticate_headers() {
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
    }
}
