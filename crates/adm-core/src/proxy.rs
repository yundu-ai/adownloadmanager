use reqwest::Proxy;
use serde::{Deserialize, Serialize};
use tracing::info;

/// Proxy configuration mode for `DownloadEngine` and `MediaDownloader`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ProxyConfig {
    /// Automatically detect Windows Registry Internet Settings / env vars (`HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`).
    #[default]
    System,
    /// Bypass all proxies and connect directly.
    Direct,
    /// Explicit proxy URL (e.g. `http://127.0.0.1:7897` or `socks5h://127.0.0.1:7897`).
    Custom(String),
}

#[derive(Debug, Clone)]
pub struct ResolvedProxy {
    pub url: Option<String>,
    pub source: &'static str,
}

/// Resolve the effective proxy URL for the given `ProxyConfig`.
pub fn resolve_proxy(config: &ProxyConfig) -> ResolvedProxy {
    match config {
        ProxyConfig::Direct => ResolvedProxy {
            url: None,
            source: "direct",
        },
        ProxyConfig::Custom(raw) => {
            let norm = normalize_proxy_url(raw);
            ResolvedProxy {
                url: norm,
                source: "custom",
            }
        }
        ProxyConfig::System => {
            // 1. Check standard environment variables first
            for var in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
                if let Ok(val) = std::env::var(var) {
                    if let Some(norm) = normalize_proxy_url(&val) {
                        return ResolvedProxy {
                            url: Some(norm),
                            source: "env",
                        };
                    }
                }
            }
            // 2. Fall back to Windows Internet Settings Registry (`ProxyEnable` + `ProxyServer`)
            if let Some(win_proxy) = read_windows_system_proxy() {
                return ResolvedProxy {
                    url: Some(win_proxy),
                    source: "windows-registry",
                };
            }
            ResolvedProxy {
                url: None,
                source: "direct (no system proxy)",
            }
        }
    }
}

/// Apply `ProxyConfig` onto a `reqwest::ClientBuilder`.
/// Automatically bypasses loopback hosts (`127.0.0.1`, `localhost`, `::1`) just like Windows `<local>`.
pub fn apply_proxy(
    mut builder: reqwest::ClientBuilder,
    config: &ProxyConfig,
) -> (reqwest::ClientBuilder, ResolvedProxy) {
    let resolved = resolve_proxy(config);
    match (&config, &resolved.url) {
        (ProxyConfig::Direct, _) => {
            builder = builder.no_proxy();
        }
        (_, Some(proxy_url)) => {
            let owned = proxy_url.clone();
            let p = Proxy::custom(move |url| {
                let is_loopback = matches!(
                    url.host_str(),
                    Some("127.0.0.1" | "localhost" | "::1" | "[::1]")
                );
                if is_loopback {
                    None
                } else {
                    Some(owned.clone())
                }
            });
            info!(proxy = %proxy_url, source = resolved.source, "configured HTTP/HTTPS proxy (bypassing loopback)");
            builder = builder.no_proxy().proxy(p);
        }
        (_, None) => {}
    }
    (builder, resolved)
}

/// Normalize proxy strings such as `127.0.0.1:7897`, `http=127.0.0.1:7897;https=127.0.0.1:7897`,
/// or `socks=127.0.0.1:1080` into a valid URL accepted by `reqwest::Proxy::all`.
pub fn normalize_proxy_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Handle Windows per-scheme list: "http=127.0.0.1:7897;https=127.0.0.1:7897;socks=127.0.0.1:7898"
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
    use std::process::Command;
    // Query HKCU Internet Settings without requiring extra winreg crate dependencies.
    // Note: CREATE_NO_WINDOW prevents flashing a console window when invoked from GUI!
    use std::os::windows::process::CommandExt;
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
