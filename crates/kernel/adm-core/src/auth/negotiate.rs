//! HTTP `407 Proxy Authentication Required` and `401 Unauthorized` challenge negotiation
//! supporting Digest (RFC 7616), NTLMv2, and Basic authentication.

use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, PROXY_AUTHORIZATION};
use reqwest::{Client, Method, Proxy, Response, StatusCode};
use tokio::time::Duration;
use url::Url;

use super::ntlm::{build_ntlm_type1, build_ntlm_type3, current_windows_filetime, parse_ntlm_type2};
use super::{
    build_basic_header, generate_client_challenge, generate_cnonce, next_digest_nc,
    parse_proxy_authenticate, parse_www_authenticate, AuthChallenge, HttpAuth,
};
use crate::error::{AdmError, Result};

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
    send_with_auth_and_proxy(
        client,
        method,
        url,
        headers,
        body,
        auth,
        None,
        None,
        header_timeout,
    )
    .await
}

/// Send an HTTP request supporting both `407 Proxy Authentication Required` (Digest, NTLMv2, Basic)
/// and `401 Unauthorized` (Digest, NTLMv2, Basic) negotiation.
#[allow(clippy::too_many_arguments)]
pub async fn send_with_auth_and_proxy(
    client: &Client,
    method: &Method,
    url: &str,
    headers: &HeaderMap,
    body: Option<&Bytes>,
    origin_auth: Option<&HttpAuth>,
    proxy_auth: Option<&HttpAuth>,
    proxy_url_no_auth: Option<&str>,
    header_timeout: Option<Duration>,
) -> Result<Response> {
    let url_auth = Url::parse(url).ok().and_then(|u| HttpAuth::from_url(&u));
    let effective_origin_auth = origin_auth.or(url_auth.as_ref());

    let mut active_client = client.clone();
    let mut persistent_proxy_hdr: Option<String> = None;

    let mut resp = send_once(
        &active_client,
        method,
        url,
        headers,
        body,
        None,
        None,
        header_timeout,
    )
    .await?;

    // Phase 1: Negotiate 407 Proxy Authentication Required (Digest / NTLMv2 / Basic).
    if resp.status() == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
        let Some(p_creds) = proxy_auth else {
            return Ok(resp);
        };
        let challenges = parse_proxy_authenticate(resp.headers());
        if challenges.is_empty() {
            return Ok(resp);
        }
        let _ = resp.bytes().await;

        let (p_resp, p_hdr, dedicated_client) = negotiate_challenge(
            &active_client,
            method,
            url,
            headers,
            body,
            p_creds,
            &challenges,
            true,
            proxy_url_no_auth,
            None,
            header_timeout,
        )
        .await?;
        resp = p_resp;
        persistent_proxy_hdr = p_hdr;
        if let Some(dc) = dedicated_client {
            active_client = dc;
        }
    }

    // Phase 2: Negotiate 401 Unauthorized (Digest / NTLMv2 / Basic) against origin server.
    if resp.status() == StatusCode::UNAUTHORIZED {
        let Some(o_creds) = effective_origin_auth else {
            return Ok(resp);
        };
        let challenges = parse_www_authenticate(resp.headers());
        if challenges.is_empty() {
            return Ok(resp);
        }
        let _ = resp.bytes().await;

        let (o_resp, _, _) = negotiate_challenge(
            &active_client,
            method,
            url,
            headers,
            body,
            o_creds,
            &challenges,
            false,
            None,
            persistent_proxy_hdr.as_deref(),
            header_timeout,
        )
        .await?;
        resp = o_resp;
    }

    Ok(resp)
}

#[allow(clippy::too_many_arguments)]
async fn negotiate_challenge(
    client: &Client,
    method: &Method,
    url: &str,
    headers: &HeaderMap,
    body: Option<&Bytes>,
    creds: &HttpAuth,
    challenges: &[AuthChallenge],
    is_proxy: bool,
    proxy_url_no_auth: Option<&str>,
    extra_proxy_auth: Option<&str>,
    header_timeout: Option<Duration>,
) -> Result<(Response, Option<String>, Option<Client>)> {
    let status_expected = if is_proxy {
        StatusCode::PROXY_AUTHENTICATION_REQUIRED
    } else {
        StatusCode::UNAUTHORIZED
    };

    // 1. Prefer Digest (RFC 7616) if advertised
    if let Some(AuthChallenge::Digest(dc)) = challenges
        .iter()
        .find(|c| matches!(c, AuthChallenge::Digest(_)))
    {
        let nc = next_digest_nc();
        let cnonce = generate_cnonce();
        let uri = if is_proxy {
            url.to_string()
        } else {
            request_uri_for_digest(url)
        };
        let auth_hdr = dc.build_authorization(
            &creds.username,
            &creds.password,
            method.as_str(),
            &uri,
            nc,
            &cnonce,
        )?;
        let (orig_h, prox_h) = if is_proxy {
            (None, Some(auth_hdr.as_str()))
        } else {
            (Some(auth_hdr.as_str()), extra_proxy_auth)
        };
        let resp = send_once(
            client,
            method,
            url,
            headers,
            body,
            orig_h,
            prox_h,
            header_timeout,
        )
        .await?;
        return Ok((resp, is_proxy.then_some(auth_hdr), None));
    }

    // 2. NTLMv2 3-way handshake: Type-1 -> 401/407 Type-2 -> Type-3 (connection-affine!)
    if let Some(AuthChallenge::Ntlm { type2_token }) = challenges
        .iter()
        .find(|c| matches!(c, AuthChallenge::Ntlm { .. }))
    {
        // Isolate proxy NTLM onto a dedicated single-connection client so concurrent workers
        // never interleave Type-1 / Type-2 / Type-3 across pooled connections.
        let dedicated = if is_proxy && type2_token.is_none() {
            proxy_url_no_auth.and_then(|pu| {
                Proxy::all(pu).ok().and_then(|p| {
                    Client::builder()
                        .no_proxy()
                        .proxy(p)
                        .pool_max_idle_per_host(1)
                        .build()
                        .ok()
                })
            })
        } else {
            None
        };
        let ntlm_client = dedicated.as_ref().unwrap_or(client);

        let t2_token = if let Some(tok) = type2_token {
            tok.clone()
        } else {
            let t1 = build_ntlm_type1();
            let (orig_h, prox_h) = if is_proxy {
                (None, Some(t1.as_str()))
            } else {
                (Some(t1.as_str()), extra_proxy_auth)
            };
            let resp2 = send_once(
                ntlm_client,
                method,
                url,
                headers,
                body,
                orig_h,
                prox_h,
                header_timeout,
            )
            .await?;
            if resp2.status() != status_expected {
                return Ok((resp2, None, dedicated));
            }
            let ch2 = if is_proxy {
                parse_proxy_authenticate(resp2.headers())
            } else {
                parse_www_authenticate(resp2.headers())
            };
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
        let (orig_h, prox_h) = if is_proxy {
            (None, Some(t3.as_str()))
        } else {
            (Some(t3.as_str()), extra_proxy_auth)
        };
        let resp3 = send_once(
            ntlm_client,
            method,
            url,
            headers,
            body,
            orig_h,
            prox_h,
            header_timeout,
        )
        .await?;
        return Ok((resp3, None, dedicated));
    }

    // 3. Fallback to HTTP Basic
    if challenges
        .iter()
        .any(|c| matches!(c, AuthChallenge::Basic { .. }))
    {
        let auth_hdr = build_basic_header(&creds.username, &creds.password);
        let (orig_h, prox_h) = if is_proxy {
            (None, Some(auth_hdr.as_str()))
        } else {
            (Some(auth_hdr.as_str()), extra_proxy_auth)
        };
        let resp = send_once(
            client,
            method,
            url,
            headers,
            body,
            orig_h,
            prox_h,
            header_timeout,
        )
        .await?;
        return Ok((resp, is_proxy.then_some(auth_hdr), None));
    }

    Err(AdmError::HttpStatus {
        status: status_expected.as_u16(),
        url: url.to_string(),
    })
}

#[allow(clippy::too_many_arguments)]
async fn send_once(
    client: &Client,
    method: &Method,
    url: &str,
    headers: &HeaderMap,
    body: Option<&Bytes>,
    authorization: Option<&str>,
    proxy_authorization: Option<&str>,
    header_timeout: Option<Duration>,
) -> Result<Response> {
    let mut hdrs = headers.clone();
    if let Some(auth_val) = authorization {
        let hv = HeaderValue::from_str(auth_val)
            .map_err(|e| AdmError::Protocol(format!("invalid Authorization header: {e}")))?;
        hdrs.insert(AUTHORIZATION, hv);
    }
    if let Some(p_val) = proxy_authorization {
        let hv = HeaderValue::from_str(p_val)
            .map_err(|e| AdmError::Protocol(format!("invalid Proxy-Authorization header: {e}")))?;
        hdrs.insert(PROXY_AUTHORIZATION, hv);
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
