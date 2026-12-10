use reqwest::Proxy;
use serde::{Deserialize, Serialize};
use tracing::info;
use url::Url;

use crate::host_rules::matches_host_pattern;
use crate::pac::{
    detect_system_pac_url, evaluate_pac_script, load_pac_script_blocking, sh_exp_match,
};

mod system;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

/// Proxy configuration mode for `DownloadEngine` and `MediaDownloader`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ProxyConfig {
    /// Automatically detect system proxy / PAC / env vars (`HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`).
    #[default]
    System,
    /// Bypass all proxies and connect directly.
    Direct,
    /// Explicit proxy URL (e.g. `http://127.0.0.1:7897` or `socks5h://127.0.0.1:7897`).
    Custom(String),
    /// Proxy Auto-Config (PAC) script loaded from a local file path or HTTP(S) URL.
    Pac {
        source: String,
        #[serde(default)]
        script: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct ResolvedProxy {
    pub url: Option<String>,
    pub source: &'static str,
    pub pac_script: Option<String>,
}

/// Check if `host` matches any entry in the user-configured proxy bypass list (exact, `*.domain`, `.domain`, or glob `*`).
pub fn is_host_bypassed(host: &str, bypass_list: &[String]) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if matches!(h.as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]") {
        return true;
    }
    bypass_list.iter().any(|pat| {
        let p = pat.trim();
        if p.is_empty() {
            return false;
        }
        if let Some(rest) = p.strip_prefix('.') {
            if rest.is_empty() {
                return false;
            }
            let wildcard = format!("*.{rest}");
            return matches_host_pattern(&wildcard, &h) || matches_host_pattern(rest, &h);
        }
        matches_host_pattern(p, &h) || sh_exp_match(&h, p)
    })
}

/// Resolve the effective proxy configuration (including loading PAC script if configured or system-detected).
pub fn resolve_proxy(config: &ProxyConfig) -> ResolvedProxy {
    match config {
        ProxyConfig::Direct => ResolvedProxy {
            url: None,
            source: "direct",
            pac_script: None,
        },
        ProxyConfig::Custom(raw) => ResolvedProxy {
            url: normalize_proxy_url(raw),
            source: "custom",
            pac_script: None,
        },
        ProxyConfig::Pac { source, script } => {
            let loaded = script
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| load_pac_script_blocking(source));
            if loaded.is_some() {
                ResolvedProxy {
                    url: Some(source.clone()),
                    source: "pac",
                    pac_script: loaded,
                }
            } else {
                ResolvedProxy {
                    url: None,
                    source: "pac (unavailable -> direct)",
                    pac_script: None,
                }
            }
        }
        ProxyConfig::System => {
            for var in [
                "HTTPS_PROXY",
                "https_proxy",
                "HTTP_PROXY",
                "http_proxy",
                "ALL_PROXY",
                "all_proxy",
            ] {
                if let Ok(val) = std::env::var(var) {
                    if let Some(norm) = normalize_proxy_url(&val) {
                        return ResolvedProxy {
                            url: Some(norm),
                            source: "env",
                            pac_script: None,
                        };
                    }
                }
            }
            if let Some(pac_url) = detect_system_pac_url() {
                if let Some(script) = load_pac_script_blocking(&pac_url) {
                    return ResolvedProxy {
                        url: Some(pac_url),
                        source: "system-pac",
                        pac_script: Some(script),
                    };
                }
            }
            if let Some((proxy_url, source)) = system::detect_os_manual_proxy() {
                return ResolvedProxy {
                    url: Some(proxy_url),
                    source,
                    pac_script: None,
                };
            }
            ResolvedProxy {
                url: None,
                source: "direct (no system proxy)",
                pac_script: None,
            }
        }
    }
}

/// Pure routing helper determining which proxy URL (or `None` for direct) applies to `target_url`.
pub fn select_proxy_for_url(
    resolved: &ResolvedProxy,
    bypass_list: &[String],
    target_url: &Url,
) -> Option<String> {
    let host = target_url.host_str().unwrap_or("");
    if is_host_bypassed(host, bypass_list) {
        return None;
    }
    if let Some(script) = &resolved.pac_script {
        return evaluate_pac_script(script, target_url.as_str(), host);
    }
    resolved.url.clone()
}

pub fn apply_proxy(
    builder: reqwest::ClientBuilder,
    config: &ProxyConfig,
) -> (reqwest::ClientBuilder, ResolvedProxy) {
    apply_proxy_with_bypass(builder, config, &[])
}

/// Redact any embedded password from a proxy URL before logging or broadcasting (ADR-0005).
pub fn redact_proxy_url(raw: &str) -> String {
    if let Ok(mut parsed) = Url::parse(raw) {
        if parsed.password().is_some() {
            let _ = parsed.set_password(Some("***"));
            return parsed.to_string();
        }
    }
    raw.to_string()
}

/// Apply `ProxyConfig` and domain bypass list onto a `reqwest::ClientBuilder`.
pub fn apply_proxy_with_bypass(
    mut builder: reqwest::ClientBuilder,
    config: &ProxyConfig,
    bypass_list: &[String],
) -> (reqwest::ClientBuilder, ResolvedProxy) {
    let resolved = resolve_proxy(config);
    match (&config, &resolved.url, &resolved.pac_script) {
        (ProxyConfig::Direct, _, _) => {
            builder = builder.no_proxy();
        }
        (_, _, Some(_)) | (_, Some(_), _) => {
            let resolved_clone = resolved.clone();
            let mut bypass_owned: Vec<String> = bypass_list.to_vec();
            if matches!(config, ProxyConfig::System) {
                for entry in system::env_no_proxy_entries() {
                    if !bypass_owned.iter().any(|b| b.eq_ignore_ascii_case(&entry)) {
                        bypass_owned.push(entry);
                    }
                }
            }
            let p =
                Proxy::custom(move |url| select_proxy_for_url(&resolved_clone, &bypass_owned, url));
            let safe_proxy = resolved.url.as_deref().map(redact_proxy_url);
            info!(
                proxy = ?safe_proxy,
                source = resolved.source,
                bypass_rules = bypass_list.len(),
                "configured HTTP/HTTPS/PAC proxy"
            );
            builder = builder.no_proxy().proxy(p);
        }
        // System proxy resolution already inspected env vars, PAC, and OS settings.
        // Disable reqwest's implicit system-proxy fallback so bypassed hosts never ignore `bypass_list`.
        _ => {
            builder = builder.no_proxy();
        }
    }
    (builder, resolved)
}

/// Normalize proxy strings such as `127.0.0.1:7897`, `http=127.0.0.1:7897;https=127.0.0.1:7897`,
/// or `socks=127.0.0.1:1080` into a valid URL accepted by `reqwest::Proxy`.
pub fn normalize_proxy_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.contains('=') {
        let mut https_val = None;
        let mut http_val = None;
        let mut socks_val = None;
        for part in trimmed.split(';') {
            let Some((k, v)) = part.trim().split_once('=') else {
                continue;
            };
            let v = v.trim();
            if v.is_empty() {
                continue;
            }
            match k.trim().to_ascii_lowercase().as_str() {
                "https" => https_val = Some(v),
                "http" => http_val = Some(v),
                "socks" | "socks5" => socks_val = Some(v),
                _ => {}
            }
        }
        if let Some(v) = https_val.or(http_val) {
            return Some(ensure_scheme(v, "http"));
        }
        if let Some(v) = socks_val {
            return Some(ensure_scheme(v, "socks5h"));
        }
        return None;
    }

    Some(ensure_scheme(trimmed, "http"))
}

pub(super) fn ensure_scheme(host_or_url: &str, default_scheme: &str) -> String {
    if host_or_url.contains("://") {
        host_or_url.to_string()
    } else {
        format!("{default_scheme}://{host_or_url}")
    }
}
