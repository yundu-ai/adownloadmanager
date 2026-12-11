//! Per-request HTTP/HTTPS proxy transport builder with PAC multi-directive failover
//! and automatic `ConnectAuthBridge` activation for HTTPS `CONNECT` 407 Digest/NTLMv2 auth.

use bytes::Bytes;
use reqwest::header::HeaderMap;
use reqwest::{Certificate, Client, ClientBuilder, Method, Proxy};
use std::net::SocketAddr;
use tokio::time::Duration;
use tracing::warn;
use url::Url;

use crate::auth::HttpAuth;
use crate::congestion::AdaptiveCongestionController;
use crate::cookie_jar::TaskCookieJar;
use crate::error::{AdmError, Result};
use crate::pac::PacDirective;
use crate::probe::{probe_request_with_options, ProbeOutcome};
use crate::proxy::redact_proxy_url;
use crate::proxy::tunnel::{split_proxy_url_auth, ConnectAuthBridge};
use crate::rate_limiter::DownloadControl;

/// Active HTTP/HTTPS transport pinned to a single working proxy candidate for a download task.
pub(crate) struct HttpTransport {
    pub client: Client,
    pub proxy_auth: Option<HttpAuth>,
    pub proxy_url_no_auth: Option<String>,
    _bridge: Option<ConnectAuthBridge>,
}

/// Shared client-building options copied from `DownloadEngine`.
#[derive(Clone)]
pub(crate) struct ClientTemplate {
    pub user_agent: String,
    pub extra_root_certs: Vec<Certificate>,
    pub dns_resolves: Vec<(String, SocketAddr)>,
}

impl ClientTemplate {
    pub fn base_builder(&self) -> ClientBuilder {
        let mut b = Client::builder()
            .pool_max_idle_per_host(32)
            .tcp_keepalive(Some(Duration::from_secs(30)))
            .connect_timeout(Duration::from_secs(20))
            .user_agent(&self.user_agent);
        for cert in &self.extra_root_certs {
            b = b.add_root_certificate(cert.clone());
        }
        for (domain, addr) in &self.dns_resolves {
            b = b.resolve(domain, *addr);
        }
        b
    }

    /// Builder with automatic redirects disabled so `probe` / workers manually follow each hop
    /// and capture per-task `Set-Cookie` headers without mutating shared clients.
    pub fn no_redirect_builder(&self) -> ClientBuilder {
        self.base_builder()
            .redirect(reqwest::redirect::Policy::none())
    }
}

/// Probe `url` by trying `candidates` in priority order, failing over to the next PAC/proxy
/// directive whenever a proxy is unreachable or fails to connect.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn probe_with_failover(
    template: &ClientTemplate,
    fallback_client: &Client,
    use_fallback_direct: bool,
    candidates: &[PacDirective],
    url: &str,
    method: &Method,
    body: Option<&Bytes>,
    extra_headers: &HeaderMap,
    origin_auth: Option<&HttpAuth>,
    stall_timeout: Duration,
    cookie_jar: Option<&TaskCookieJar>,
    congestion: Option<&AdaptiveCongestionController>,
    control: Option<&DownloadControl>,
) -> Result<(HttpTransport, ProbeOutcome)> {
    let target_is_https = Url::parse(url)
        .map(|u| u.scheme().eq_ignore_ascii_case("https"))
        .unwrap_or(false);

    let effective: Vec<PacDirective> = if candidates.is_empty() {
        vec![PacDirective::Direct]
    } else {
        candidates.to_vec()
    };

    let mut last_err: Option<AdmError> = None;
    for (idx, directive) in effective.iter().enumerate() {
        let has_more = idx + 1 < effective.len();
        let transport = match build_transport_for_directive(
            template,
            fallback_client,
            use_fallback_direct,
            directive,
            target_is_https,
            stall_timeout,
        )
        .await
        {
            Ok(t) => t,
            Err(e) => {
                if has_more {
                    warn!(error = %e, "failed to prepare proxy candidate, failing over");
                    last_err = Some(e);
                    continue;
                }
                return Err(e);
            }
        };

        match probe_request_with_options(
            &transport.client,
            url,
            method,
            body,
            extra_headers,
            origin_auth,
            transport.proxy_auth.as_ref(),
            transport.proxy_url_no_auth.as_deref(),
            Some(stall_timeout),
            cookie_jar,
            congestion,
            control,
        )
        .await
        {
            Ok(outcome) => return Ok((transport, outcome)),
            Err(e) if has_more && is_failover_error(&e) => {
                let label = directive
                    .as_proxy_url()
                    .map(redact_proxy_url)
                    .unwrap_or_else(|| "DIRECT".to_string());
                warn!(
                    proxy = %label,
                    error = %e,
                    "proxy directive unreachable, failing over to next PAC/proxy candidate"
                );
                last_err = Some(e);
            }
            Err(e) => return Err(e),
        }
    }

    Err(last_err.unwrap_or_else(|| AdmError::Protocol("all proxy directives failed".into())))
}

async fn build_transport_for_directive(
    template: &ClientTemplate,
    fallback_client: &Client,
    use_fallback_direct: bool,
    directive: &PacDirective,
    target_is_https: bool,
    io_timeout: Duration,
) -> Result<HttpTransport> {
    match directive {
        PacDirective::Direct => {
            if use_fallback_direct {
                Ok(HttpTransport {
                    client: fallback_client.clone(),
                    proxy_auth: None,
                    proxy_url_no_auth: None,
                    _bridge: None,
                })
            } else {
                let client = template.no_redirect_builder().no_proxy().build()?;
                Ok(HttpTransport {
                    client,
                    proxy_auth: None,
                    proxy_url_no_auth: None,
                    _bridge: None,
                })
            }
        }
        PacDirective::Proxy(proxy_url) => {
            let target = split_proxy_url_auth(proxy_url)?;
            if target.is_socks5() {
                let p = Proxy::all(proxy_url)?;
                let client = template.no_redirect_builder().no_proxy().proxy(p).build()?;
                return Ok(HttpTransport {
                    client,
                    proxy_auth: None,
                    proxy_url_no_auth: None,
                    _bridge: None,
                });
            }

            if target_is_https && target.is_http_like() {
                // Route HTTPS CONNECT through our auth-aware bridge so 407 Digest/NTLMv2/Basic
                // proxy challenges are negotiated cleanly on each tunnel.
                let bridge = ConnectAuthBridge::start(target, io_timeout).await?;
                let p = Proxy::all(bridge.proxy_url())?;
                let client = template.no_redirect_builder().no_proxy().proxy(p).build()?;
                return Ok(HttpTransport {
                    client,
                    proxy_auth: None,
                    proxy_url_no_auth: None,
                    _bridge: Some(bridge),
                });
            }

            // Plain HTTP over HTTP proxy: strip userinfo from reqwest's proxy URL so reqwest
            // does not force Basic auth, allowing `send_with_auth_and_proxy` to negotiate
            // 407 Digest, NTLMv2, or Basic transparently.
            let p = Proxy::all(&target.url_without_auth)?;
            let client = template.no_redirect_builder().no_proxy().proxy(p).build()?;
            Ok(HttpTransport {
                client,
                proxy_auth: target.auth,
                proxy_url_no_auth: Some(target.url_without_auth),
                _bridge: None,
            })
        }
    }
}

fn is_failover_error(err: &AdmError) -> bool {
    match err {
        AdmError::Http(e) => e.is_connect() || e.is_timeout() || e.is_request(),
        AdmError::Io(_) | AdmError::Stalled { .. } => true,
        AdmError::HttpStatus { status, .. } => matches!(*status, 502 | 503 | 504),
        _ => false,
    }
}
