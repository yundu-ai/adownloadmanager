//! Manual HTTP redirect loop (301/302/303/307/308) with per-task `TaskCookieJar` capture
//! and origin/proxy 401/407 authentication.

use bytes::Bytes;
use reqwest::header::{HeaderMap, AUTHORIZATION, COOKIE, LOCATION};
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
            hop_headers.remove(COOKIE);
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

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderValue, SET_COOKIE};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn cross_origin_redirect_strips_caller_cookie_but_applies_target_jar_cookie() {
        // Target origin (different port -> different origin) echoes received Cookie header.
        let target_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_addr = target_listener.local_addr().unwrap();
        let target_server = tokio::spawn(async move {
            let (mut sock, _) = target_listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let req_text = String::from_utf8_lossy(&buf[..n]);
            let cookie_line = req_text
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("cookie:"))
                .unwrap_or("")
                .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                cookie_line.len(),
                cookie_line
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        // Origin A redirects to Origin B.
        let origin_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin_addr = origin_listener.local_addr().unwrap();
        let target_url = format!("http://127.0.0.1:{}/final", target_addr.port());
        let loc_for_server = target_url.clone();
        let origin_server = tokio::spawn(async move {
            let (mut sock, _) = origin_listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await.unwrap();
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: {loc_for_server}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        let jar = TaskCookieJar::new();
        let mut target_set = HeaderMap::new();
        target_set.insert(SET_COOKIE, HeaderValue::from_static("target_tok=ok; Path=/"));
        jar.store_from_response(&Url::parse(&target_url).unwrap(), &target_set);

        let mut base_headers = HeaderMap::new();
        base_headers.insert(COOKIE, HeaderValue::from_static("origin_secret=leak_me_not"));
        base_headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer topsecret"));

        let client = Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).build().unwrap();
        let (_, resp) = send_with_redirects_and_cookies(
            &client,
            &Method::GET,
            &format!("http://127.0.0.1:{}/start", origin_addr.port()),
            &base_headers,
            None,
            None,
            None,
            None,
            Some(Duration::from_secs(5)),
            Some(&jar),
        )
        .await
        .unwrap();

        let body = resp.text().await.unwrap();
        origin_server.await.unwrap();
        target_server.await.unwrap();

        assert!(
            !body.contains("origin_secret"),
            "caller Cookie leaked across origins: {body}"
        );
        assert!(
            body.contains("target_tok=ok"),
            "target-origin jar cookie was not applied: {body}"
        );
    }
}
