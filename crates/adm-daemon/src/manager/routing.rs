//! Network routing & credential helpers for `DownloadManager`:
//! - Settings -> `ProxyConfig` (including per-protocol HTTP/HTTPS/FTP/SOCKS5 proxies)
//! - Per-host connection limit rules
//! - Directory-prefix `SiteLogin` matching (host specificity -> longest segment-safe path prefix)
//! - Optional per-task `proxy_override` client builders

use adm_core::{
    apply_proxy_with_bypass, is_host_bypassed, redact_proxy_url, resolve_max_connections,
    select_best_host_and_path_match, select_proxy_candidates_for_url, HostConnectionRule, HttpAuth,
    PacDirective, ProtocolProxies, ProxyConfig,
};
use adm_ipc::{MessageBody, ZipEntryInfoDto};
use adm_media::MediaDownloader;
use adm_store::AppSettings;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

use super::DownloadManager;

#[cfg(test)]
#[path = "routing_tests.rs"]
mod tests;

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
    let trimmed = proxy_override.trim();
    let cfg = if let Some(script) = trimmed.strip_prefix("pac_data:") {
        ProxyConfig::Pac {
            source: "browser-pac-inline".to_string(),
            script: Some(script.to_string()),
        }
    } else if let Some(pac_src) = trimmed
        .strip_prefix("pac:")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ProxyConfig::Pac {
            source: pac_src.to_string(),
            script: None,
        }
    } else {
        let candidates = adm_core::parse_proxy_override(trimmed);
        let first = candidates.into_iter().next()?;
        match first {
            adm_core::PacDirective::Direct => ProxyConfig::Direct,
            adm_core::PacDirective::Proxy(url) => ProxyConfig::Custom(url),
        }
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

    pub async fn set_proxy(
        &self,
        config: adm_core::ProxyConfig,
    ) -> adm_core::Result<adm_core::ResolvedProxy> {
        let mut s = self.settings().await;
        match &config {
            adm_core::ProxyConfig::System => s.proxy_mode = "system".into(),
            adm_core::ProxyConfig::Direct => s.proxy_mode = "direct".into(),
            adm_core::ProxyConfig::Custom(_) | adm_core::ProxyConfig::PerProtocol(_) => {
                s.proxy_mode = "manual".into()
            }
            adm_core::ProxyConfig::Pac { source, .. } => {
                s.proxy_mode = "pac".into();
                s.proxy_pac_url = source.clone();
            }
        }
        let new_engine = Arc::new(adm_core::DownloadEngine::with_proxy_bypass_and_ua(
            &config,
            &s.proxy_bypass_list,
            &s.default_user_agent,
        )?);
        let resolved = new_engine.resolved_proxy().clone();
        let new_media = Arc::new(MediaDownloader::with_global_limiter(
            new_engine.client().clone(),
            self.global_limiter.clone(),
        ));
        *self.engine.write().await = new_engine;
        *self.media.write().await = new_media;
        *self.settings.write().await = s.clone();
        let _ = self.store.save_settings(&s);
        Ok(resolved)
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

    /// Preview entries inside a remote ZIP archive via tail HTTP Range, applying stored
    /// `SiteLogin` credentials and the engine's proxy/PAC/override routing.
    pub(crate) async fn handle_preview_remote_zip(
        &self,
        url: String,
        headers: HashMap<String, String>,
        proxy_override: Option<String>,
    ) -> MessageBody {
        let skip_site_login = headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("x-adm-skip-site-login"));
        let clean_headers: HashMap<String, String> = headers
            .into_iter()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("x-adm-skip-site-login"))
            .collect();
        let auth = if skip_site_login {
            None
        } else {
            self.resolve_site_auth(&url).await
        };
        let proxy_ov = proxy_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let engine = self.current_engine().await;
        match engine
            .preview_remote_zip(
                &url,
                &clean_headers,
                auth.as_ref(),
                proxy_ov,
                Duration::from_secs(20),
            )
            .await
        {
            Ok(preview) => MessageBody::RemoteZipPreviewResult {
                url: preview.final_url,
                total_bytes: preview.total_archive_bytes,
                entries: preview
                    .entries
                    .into_iter()
                    .map(|e| ZipEntryInfoDto {
                        path: e.path,
                        compressed_size: e.compressed_size,
                        uncompressed_size: e.uncompressed_size,
                        is_dir: e.is_dir,
                        crc32: e.crc32,
                    })
                    .collect(),
            },
            Err(e) => MessageBody::Error {
                code: "zip_preview_failed".into(),
                message: e.to_string(),
            },
        }
    }

    /// Evaluate the active proxy, per-protocol rules, bypass list, and PAC JS engine for `url`.
    pub(crate) async fn handle_test_proxy_route(&self, raw_url: String) -> MessageBody {
        let trimmed = raw_url.trim().to_string();
        let parsed = match Url::parse(&trimmed) {
            Ok(u) if matches!(u.scheme(), "http" | "https" | "ftp" | "ftps") => u,
            Ok(u) => {
                return MessageBody::ProxyRouteTestResult {
                    url: trimmed,
                    resolved_route: String::new(),
                    bypassed: false,
                    error: Some(format!("unsupported URL scheme '{}'", u.scheme())),
                };
            }
            Err(e) => {
                return MessageBody::ProxyRouteTestResult {
                    url: trimmed,
                    resolved_route: String::new(),
                    bypassed: false,
                    error: Some(format!("invalid URL: {e}")),
                };
            }
        };

        let cfg = self.settings().await;
        let resolved = self.resolved_proxy().await;
        let mut bypass = cfg.proxy_bypass_list.clone();
        if cfg.proxy_mode == "system" {
            for var in ["NO_PROXY", "no_proxy"] {
                if let Ok(raw) = std::env::var(var) {
                    for entry in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        if !bypass.iter().any(|b| b.eq_ignore_ascii_case(entry)) {
                            bypass.push(entry.to_string());
                        }
                    }
                }
            }
        }

        let host = parsed.host_str().unwrap_or("");
        let bypassed = is_host_bypassed(host, &bypass);
        if bypassed {
            return MessageBody::ProxyRouteTestResult {
                url: parsed.to_string(),
                resolved_route: "DIRECT".to_string(),
                bypassed: true,
                error: None,
            };
        }

        if cfg.proxy_mode == "pac"
            && !cfg.proxy_pac_url.trim().is_empty()
            && resolved.pac_script.is_none()
        {
            return MessageBody::ProxyRouteTestResult {
                url: parsed.to_string(),
                resolved_route: "DIRECT".to_string(),
                bypassed: false,
                error: Some(format!(
                    "PAC script '{}' could not be loaded (falling back to DIRECT)",
                    cfg.proxy_pac_url.trim()
                )),
            };
        }

        let candidates = select_proxy_candidates_for_url(&resolved, &bypass, &parsed, None);
        let resolved_route = format_pac_candidates(&candidates);
        MessageBody::ProxyRouteTestResult {
            url: parsed.to_string(),
            resolved_route,
            bypassed: false,
            error: None,
        }
    }
}

pub(crate) fn format_pac_candidates(candidates: &[PacDirective]) -> String {
    if candidates.is_empty() {
        return "DIRECT".to_string();
    }
    candidates
        .iter()
        .map(|d| match d {
            PacDirective::Direct => "DIRECT".to_string(),
            PacDirective::Proxy(u) => redact_proxy_url(u),
        })
        .collect::<Vec<_>>()
        .join(" -> ")
}
