use reqwest::Proxy;
use serde::{Deserialize, Serialize};
use tracing::info;
use url::Url;

use crate::host_rules::matches_host_pattern;
use crate::pac::{
    detect_system_pac_url, evaluate_pac_script, load_pac_script_blocking, sh_exp_match,
};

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

/// Check if `host` matches any entry in the user-configured proxy bypass list (exact, `*.domain`, or glob `*`).
pub fn is_host_bypassed(host: &str, bypass_list: &[String]) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if matches!(h.as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]") {
        return true;
    }
    bypass_list.iter().any(|pat| {
        let p = pat.trim();
        !p.is_empty() && (matches_host_pattern(&h, p) || sh_exp_match(&h, p))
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
            if let Some(win_proxy) = read_windows_system_proxy() {
                return ResolvedProxy {
                    url: Some(win_proxy),
                    source: "windows-registry",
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
            let bypass_owned: Vec<String> = bypass_list.to_vec();
            let p = Proxy::custom(move |url| select_proxy_for_url(&resolved_clone, &bypass_owned, url));
            let safe_proxy = resolved.url.as_deref().map(redact_proxy_url);
            info!(
                proxy = ?safe_proxy,
                source = resolved.source,
                bypass_rules = bypass_list.len(),
                "configured HTTP/HTTPS/PAC proxy"
            );
            builder = builder.no_proxy().proxy(p);
        }
        _ => {}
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

fn ensure_scheme(host_or_url: &str, default_scheme: &str) -> String {
    if host_or_url.contains("://") {
        host_or_url.to_string()
    } else {
        format!("{default_scheme}://{host_or_url}")
    }
}

#[cfg(windows)]
fn read_windows_system_proxy() -> Option<String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let out = Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut enabled = false;
    let mut server: Option<String> = None;

    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3 {
            if parts[0].eq_ignore_ascii_case("ProxyEnable") && parts[2] == "0x1" {
                enabled = true;
            } else if parts[0].eq_ignore_ascii_case("ProxyServer") {
                server = Some(parts[2..].join(" "));
            }
        }
    }

    if enabled {
        server.as_deref().and_then(normalize_proxy_url)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn read_windows_system_proxy() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_proxy_formats() {
        assert_eq!(
            normalize_proxy_url("127.0.0.1:7897"),
            Some("http://127.0.0.1:7897".into())
        );
        assert_eq!(
            normalize_proxy_url("http=127.0.0.1:7890;https=127.0.0.1:7897"),
            Some("http://127.0.0.1:7897".into())
        );
        assert_eq!(
            normalize_proxy_url("socks5h://127.0.0.1:1080"),
            Some("socks5h://127.0.0.1:1080".into())
        );
        assert_eq!(
            normalize_proxy_url("socks=127.0.0.1:1080"),
            Some("socks5h://127.0.0.1:1080".into())
        );
    }
}
