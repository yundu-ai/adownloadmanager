use reqwest::Proxy;
use serde::{Deserialize, Serialize};
use tracing::info;
use url::Url;

use crate::host_rules::matches_host_pattern;
use crate::pac::{
    detect_system_pac_url, evaluate_pac_directives, evaluate_pac_script, load_pac_script_blocking,
    parse_pac_directives, sh_exp_match, PacDirective,
};

mod system;
pub(crate) mod session;
pub mod socks5;
pub mod tunnel;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

pub use socks5::open_socks5_tunnel;
pub use tunnel::{open_http_connect_tunnel, split_proxy_url_auth, ConnectAuthBridge, ProxyTarget};

/// Independent proxy URLs per network protocol (HTTP, HTTPS, FTP, and optional SOCKS5 fallback).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProtocolProxies {
    pub http: Option<String>,
    pub https: Option<String>,
    pub ftp: Option<String>,
    pub socks5: Option<String>,
}

impl ProtocolProxies {
    pub fn normalized(&self) -> Self {
        Self {
            http: self
                .http
                .as_deref()
                .and_then(|s| normalize_with_default_scheme(s, "http")),
            https: self
                .https
                .as_deref()
                .and_then(|s| normalize_with_default_scheme(s, "http")),
            ftp: self
                .ftp
                .as_deref()
                .and_then(|s| normalize_with_default_scheme(s, "http")),
            socks5: self
                .socks5
                .as_deref()
                .and_then(|s| normalize_with_default_scheme(s, "socks5h")),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.http.is_none()
            && self.https.is_none()
            && self.ftp.is_none()
            && self.socks5.is_none()
    }

    /// Resolve the effective proxy URL for a target URL scheme (`http`, `https`, `ftp`, `ftps`).
    /// Falls back to `socks5` when a protocol-specific proxy is not set.
    pub fn for_scheme(&self, scheme: &str) -> Option<&str> {
        match scheme.trim().to_ascii_lowercase().as_str() {
            "http" => self.http.as_deref().or(self.socks5.as_deref()),
            "https" => self.https.as_deref().or(self.socks5.as_deref()),
            "ftp" | "ftps" => self.ftp.as_deref().or(self.socks5.as_deref()),
            _ => self.socks5.as_deref(),
        }
    }

    /// Human-readable redacted summary for diagnostics / IPC broadcasts (ADR-0005).
    pub fn redacted_summary(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(u) = &self.http {
            parts.push(format!("http={}", redact_proxy_url(u)));
        }
        if let Some(u) = &self.https {
            parts.push(format!("https={}", redact_proxy_url(u)));
        }
        if let Some(u) = &self.ftp {
            parts.push(format!("ftp={}", redact_proxy_url(u)));
        }
        if let Some(u) = &self.socks5 {
            parts.push(format!("socks5={}", redact_proxy_url(u)));
        }
        (!parts.is_empty()).then(|| parts.join("; "))
    }
}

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
    /// Independent proxy URLs per protocol (`http`, `https`, `ftp`, `socks5`).
    PerProtocol(ProtocolProxies),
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
    pub per_protocol: Option<ProtocolProxies>,
}

impl ResolvedProxy {
    /// Redacted summary string suitable for UI display and IPC broadcasts (ADR-0005).
    pub fn display_label(&self) -> String {
        if let Some(pp) = &self.per_protocol {
            if let Some(summary) = pp.redacted_summary() {
                return format!("{summary} ({})", self.source);
            }
        }
        match &self.url {
            Some(u) => format!("{} ({})", redact_proxy_url(u), self.source),
            None => self.source.to_string(),
        }
    }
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
            per_protocol: None,
        },
        ProxyConfig::Custom(raw) => ResolvedProxy {
            url: normalize_proxy_url(raw),
            source: "custom",
            pac_script: None,
            per_protocol: None,
        },
        ProxyConfig::PerProtocol(raw) => {
            let norm = raw.normalized();
            if norm.is_empty() {
                ResolvedProxy {
                    url: None,
                    source: "direct",
                    pac_script: None,
                    per_protocol: None,
                }
            } else {
                let summary = norm.redacted_summary();
                ResolvedProxy {
                    url: summary,
                    source: "per-protocol",
                    pac_script: None,
                    per_protocol: Some(norm),
                }
            }
        }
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
                    per_protocol: None,
                }
            } else {
                ResolvedProxy {
                    url: None,
                    source: "pac (unavailable -> direct)",
                    pac_script: None,
                    per_protocol: None,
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
                            per_protocol: None,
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
                        per_protocol: None,
                    };
                }
            }
            if let Some((proxy_url, source)) = system::detect_os_manual_proxy() {
                return ResolvedProxy {
                    url: Some(proxy_url),
                    source,
                    pac_script: None,
                    per_protocol: None,
                };
            }
            ResolvedProxy {
                url: None,
                source: "direct (no system proxy)",
                pac_script: None,
                per_protocol: None,
            }
        }
    }
}

/// Parse an explicit task-level `proxy_override` (single URL, `"direct"`, or PAC directive string)
/// into ordered `PacDirective` candidates.
pub fn parse_proxy_override(raw: &str) -> Vec<PacDirective> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.eq_ignore_ascii_case("direct") || trimmed.eq_ignore_ascii_case("none") {
        return vec![PacDirective::Direct];
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.starts_with("PROXY ")
        || upper.starts_with("HTTPS ")
        || upper.starts_with("HTTP ")
        || upper.starts_with("SOCKS ")
        || upper.starts_with("SOCKS4 ")
        || upper.starts_with("SOCKS5 ")
        || upper.starts_with("DIRECT")
    {
        let dirs = parse_pac_directives(trimmed);
        if !dirs.is_empty() {
            return dirs;
        }
    }
    match normalize_proxy_url(trimmed) {
        Some(url) => vec![PacDirective::Proxy(url)],
        None => vec![PacDirective::Direct],
    }
}

/// Return the ordered list of proxy failover candidates for `target_url`, honoring:
/// 1. `bypass_list` (always Direct, including for per-protocol proxies & task-level overrides)
/// 2. Optional task-level `proxy_override` (e.g. forwarded by browser extension)
/// 3. PAC directives (all semicolon-separated entries in order)
/// 4. Per-protocol proxy rules (`http`, `https`, `ftp`, with `socks5` fallback)
/// 5. Single global proxy URL
pub fn select_proxy_candidates_for_url(
    resolved: &ResolvedProxy,
    bypass_list: &[String],
    target_url: &Url,
    proxy_override: Option<&str>,
) -> Vec<PacDirective> {
    let host = target_url.host_str().unwrap_or("");
    if is_host_bypassed(host, bypass_list) {
        return vec![PacDirective::Direct];
    }
    if let Some(ov) = proxy_override.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(script) = ov.strip_prefix("pac_data:") {
            let dirs = evaluate_pac_directives(script, target_url.as_str(), host);
            return if dirs.is_empty() {
                vec![PacDirective::Direct]
            } else {
                dirs
            };
        }
        if let Some(pac_src) = ov.strip_prefix("pac:").map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(script) = load_pac_script_blocking(pac_src) {
                let dirs = evaluate_pac_directives(&script, target_url.as_str(), host);
                return if dirs.is_empty() {
                    vec![PacDirective::Direct]
                } else {
                    dirs
                };
            }
            return vec![PacDirective::Direct];
        }
        let dirs = parse_proxy_override(ov);
        if !dirs.is_empty() {
            return dirs;
        }
    }
    if let Some(script) = &resolved.pac_script {
        let dirs = evaluate_pac_directives(script, target_url.as_str(), host);
        return if dirs.is_empty() {
            vec![PacDirective::Direct]
        } else {
            dirs
        };
    }
    if let Some(pp) = &resolved.per_protocol {
        return match pp.for_scheme(target_url.scheme()) {
            Some(u) => vec![PacDirective::Proxy(u.to_string())],
            None => vec![PacDirective::Direct],
        };
    }
    match &resolved.url {
        Some(u) => vec![PacDirective::Proxy(u.clone())],
        None => vec![PacDirective::Direct],
    }
}

/// Pure routing helper determining which primary proxy URL (or `None` for direct) applies to `target_url`.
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
    if let Some(pp) = &resolved.per_protocol {
        return pp.for_scheme(target_url.scheme()).map(str::to_string);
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

/// Collect effective bypass entries (combining explicit `bypass_list` with `NO_PROXY` in System mode).
pub(crate) fn effective_bypass_list(config: &ProxyConfig, bypass_list: &[String]) -> Vec<String> {
    let mut bypass_owned: Vec<String> = bypass_list.to_vec();
    if matches!(config, ProxyConfig::System) {
        for entry in system::env_no_proxy_entries() {
            if !bypass_owned.iter().any(|b| b.eq_ignore_ascii_case(&entry)) {
                bypass_owned.push(entry);
            }
        }
    }
    bypass_owned
}

/// Apply `ProxyConfig` and domain bypass list onto a `reqwest::ClientBuilder`.
pub fn apply_proxy_with_bypass(
    mut builder: reqwest::ClientBuilder,
    config: &ProxyConfig,
    bypass_list: &[String],
) -> (reqwest::ClientBuilder, ResolvedProxy) {
    let resolved = resolve_proxy(config);
    let has_proxy =
        resolved.pac_script.is_some() || resolved.per_protocol.is_some() || resolved.url.is_some();
    match (config, has_proxy) {
        (ProxyConfig::Direct, _) | (_, false) => {
            builder = builder.no_proxy();
        }
        (_, true) => {
            let resolved_clone = resolved.clone();
            let bypass_owned = effective_bypass_list(config, bypass_list);
            let p =
                Proxy::custom(move |url| select_proxy_for_url(&resolved_clone, &bypass_owned, url));
            let safe_proxy = resolved.display_label();
            info!(
                proxy = %safe_proxy,
                source = resolved.source,
                bypass_rules = bypass_list.len(),
                "configured HTTP/HTTPS/PerProtocol/PAC proxy"
            );
            builder = builder.no_proxy().proxy(p);
        }
    }
    (builder, resolved)
}

/// Normalize proxy strings such as `127.0.0.1:7897`, `http=127.0.0.1:7897;https=127.0.0.1:7897`,
/// or `socks=127.0.0.1:1080` into a valid URL accepted by `reqwest::Proxy`.
pub fn normalize_proxy_url(raw: &str) -> Option<String> {
    normalize_with_default_scheme(raw, "http")
}

fn normalize_with_default_scheme(raw: &str, default_scheme: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.contains('=') && !trimmed.contains("://") {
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

    Some(ensure_scheme(trimmed, default_scheme))
}

pub(super) fn ensure_scheme(host_or_url: &str, default_scheme: &str) -> String {
    if host_or_url.contains("://") {
        host_or_url.to_string()
    } else {
        format!("{default_scheme}://{host_or_url}")
    }
}
