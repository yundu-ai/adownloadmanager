//! Manual HTTP redirect loop (301/302/303/307/308) with per-task `TaskCookieJar` capture
//! and origin/proxy 401/407 authentication.

use bytes::Bytes;
use reqwest::header::{HeaderMap, AUTHORIZATION, LOCATION};
use reqwest::{Client, Method, Response, StatusCode};
use tokio::time::Duration;
use url::Url;

use crate::auth::{send_with_auth_and_proxy, HttpAuth};
use crate::cookie_jar::TaskCookieJar;
use crate::error::{AdmError, Result};

pub const MAX_REDIRECTS: usize = 10;

fn origin_tuple(url: &Url) -> (String, Option<String>, Option<u16>) {
    (
        url.scheme().to_ascii_lowercase(),
        url.host_str().map(|h| h.to_ascii_lowercase()),
        url.port_or_known_default(),
    )
}

fn is_redirect_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    )
}

/// Send an HTTP request while manually following up to `MAX_REDIRECTS` redirects (301/302/303/307/308),
/// capturing `Set-Cookie` headers into `cookie_jar` on every hop and merging matching cookies into
/// every subsequent hop's `Cookie` header without clobbering caller cookies of different names.
#[allow(clippy::too_many_arguments)]
pub async fn send_with_redirects_and_cookies(
    client: &Client,
    method: &Method,
    url: &str,
    base_headers: &HeaderMap,
    body: Option<&Bytes>,
    origin_auth: Option<&HttpAuth>,
    proxy_auth: Option<&HttpAuth>,
    proxy_url_no_auth: Option<&str>,
    header_timeout: Option<Duration>,
    cookie_jar: Option<&TaskCookieJar>,
) -> Result<(Url, Response)> {
    let mut current_url = Url::parse(url)?;
    let initial_origin = origin_tuple(&current_url);
    let mut current_method = method.clone();
    let mut current_body = body.cloned();

    for hop in 0..=MAX_REDIRECTS {
        let mut hop_headers = base_headers.clone();
        let same_origin = origin_tuple(&current_url) == initial_origin;
        let hop_origin_auth = if same_origin {
            origin_auth
        } else {
            hop_headers.remove(AUTHORIZATION);
            None
        };
        if let Some(jar) = cookie_jar {
            jar.apply_to_headers(&current_url, &mut hop_headers);
        }

        let resp = send_with_auth_and_proxy(
            client,
            &current_method,
            current_url.as_str(),
            &hop_headers,
            current_body.as_ref(),
            hop_origin_auth,
            proxy_auth,
            proxy_url_no_auth,
            header_timeout,
        )
        .await?;

        if let Some(jar) = cookie_jar {
            jar.store_from_response(&current_url, resp.headers());
        }

        let status = resp.status();
        if is_redirect_status(status) {
            if let Some(loc) = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok()) {
                if hop >= MAX_REDIRECTS {
                    return Err(AdmError::Protocol(format!(
                        "too many redirects (exceeded {MAX_REDIRECTS} hops)"
                    )));
                }
                let next_url = current_url.join(loc.trim())?;
                match status {
                    StatusCode::SEE_OTHER
                        if current_method != Method::GET && current_method != Method::HEAD =>
                    {
                        current_method = Method::GET;
                        current_body = None;
                    }
                    StatusCode::MOVED_PERMANENTLY | StatusCode::FOUND
                        if current_method == Method::POST =>
                    {
                        current_method = Method::GET;
                        current_body = None;
                    }
                    _ => {}
                }
                drop(resp);
                current_url = next_url;
                continue;
            }
        }

        let resolved_url = resp.url().clone();
        return Ok((resolved_url, resp));
    }

    Err(AdmError::Protocol(format!(
        "too many redirects (exceeded {MAX_REDIRECTS} hops)"
    )))
}
