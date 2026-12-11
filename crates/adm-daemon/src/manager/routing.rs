//! Network routing & credential helpers for `DownloadManager`:
//! - Settings -> `ProxyConfig` (including per-protocol HTTP/HTTPS/FTP/SOCKS5 proxies)
//! - Per-host connection limit rules
//! - Directory-prefix `SiteLogin` matching (host specificity -> longest segment-safe path prefix)
//! - Optional per-task `proxy_override` client builders

use adm_core::{
    apply_proxy_with_bypass, resolve_max_connections, select_best_host_and_path_match,
    HostConnectionRule, HttpAuth, ProtocolProxies, ProxyConfig,
};
use adm_media::MediaDownloader;
use adm_store::AppSettings;
use reqwest::Client;
use std::sync::Arc;
use std::time::Duration;

use super::DownloadManager;

pub(crate) fn proxy_config_from_settings(s: &AppSettings) -> ProxyConfig {
    match s.proxy_mode.as_str() {
        "direct" => ProxyConfig::Direct,
        "manual" => {
            let pp = ProtocolProxies {
                http: s
                    .per_protocol_proxies
                    .http
                    .as_ref()
                    .and_then(|spec| spec.to_proxy_url("http")),
                https: s
                    .per_protocol_proxies
                    .https
                    .as_ref()
                    .and_then(|spec| spec.to_proxy_url("http")),
                ftp: s
                    .per_protocol_proxies
                    .ftp
                    .as_ref()
                    .and_then(|spec| spec.to_proxy_url("http")),
                socks5: s
                    .per_protocol_proxies
                    .socks5
                    .as_ref()
                    .and_then(|spec| spec.to_proxy_url("socks5h")),
            };
            if !pp.is_empty() {
                ProxyConfig::PerProtocol(pp)
            } else {
                s.manual_proxy_url()
                    .map(ProxyConfig::Custom)
                    .unwrap_or(ProxyConfig::Direct)
            }
        }
        "pac" => {
            let src = s.proxy_pac_url.trim().to_string();
            if src.is_empty() {
                ProxyConfig::System
            } else {
                ProxyConfig::Pac {
                    source: src,
                    script: None,
                }
            }
        }
        _ => ProxyConfig::System,
    }
}

pub(crate) fn build_client_with_proxy_override(
    proxy_override: &str,
    bypass_list: &[String],
    user_agent: &str,
) -> Option<Client> {
    let candidates = adm_core::parse_proxy_override(proxy_override);
    let first = candidates.into_iter().next()?;
    let cfg = match first {
        adm_core::PacDirective::Direct => ProxyConfig::Direct,
        adm_core::PacDirective::Proxy(url) => ProxyConfig::Custom(url),
    };
    let ua = if user_agent.trim().is_empty() {
        adm_core::DEFAULT_USER_AGENT
    } else {
        user_agent.trim()
    };
    let builder = Client::builder()
        .pool_max_idle_per_host(16)
        .connect_timeout(Duration::from_secs(20))
        .user_agent(ua);
    let (builder, _) = apply_proxy_with_bypass(builder, &cfg, bypass_list);
    builder.build().ok()
}

impl DownloadManager {
    pub async fn resolve_effective_connections(
        &self,
        url: &str,
        explicit: Option<usize>,
    ) -> usize {
        let cfg = self.settings().await;
        let rules: Vec<HostConnectionRule> = cfg
            .host_connection_rules
            .iter()
            .map(|r| HostConnectionRule::new(r.pattern.clone(), r.max_connections))
            .collect();
        resolve_max_connections(url, cfg.default_max_connections, explicit, &rules)
    }

    /// Resolve stored `SiteLogin` credentials for `url`, filtering by protocol (`http`/`ftp`/`all`),
    /// ranking by host specificity first (`exact > *.suffix > *`) and then by longest segment-safe
    /// `path_prefix` (empty prefix matches the entire host as lowest priority).
    pub async fn resolve_site_auth(&self, url: &str) -> Option<HttpAuth> {
        let cfg = self.settings().await;
        let scheme = url
            .split_once("://")
            .map(|(s, _)| s.to_ascii_lowercase())
            .unwrap_or_else(|| "http".to_string());
        let is_ftp = scheme == "ftp" || scheme == "ftps";
        let matching: Vec<_> = cfg
            .site_logins
            .iter()
            .filter(|l| {
                let p = l.protocol.trim().to_ascii_lowercase();
                if p.is_empty() || p == "all" {
                    true
                } else if is_ftp {
                    p == "ftp" || p == "ftps"
                } else {
                    p == "http" || p == "https"
                }
            })
            .cloned()
            .collect();
        let login = select_best_host_and_path_match(
            url,
            &matching,
            |l| l.pattern.as_str(),
            |l| l.path_prefix.as_str(),
        )?;
        let mut auth = HttpAuth::new(login.username.clone(), login.password.clone());
        auth.domain = login.domain.clone();
        Some(auth)
    }

    pub(crate) async fn media_downloader_for_override(
        &self,
        proxy_override: Option<&str>,
    ) -> Arc<MediaDownloader> {
        if let Some(ov) = proxy_override.map(str::trim).filter(|s| !s.is_empty()) {
            let cfg = self.settings().await;
            if let Some(client) = build_client_with_proxy_override(
                ov,
                &cfg.proxy_bypass_list,
                &cfg.default_user_agent,
            ) {
                return Arc::new(MediaDownloader::with_global_limiter(
                    client,
                    self.global_limiter.clone(),
                ));
            }
        }
        self.current_media().await
    }
}
