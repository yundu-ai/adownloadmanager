pub mod dns;
mod eval;
mod host_fns;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::Path;

pub use dns::{clear_dns_cache, dns_resolve, my_ip_address, with_scoped_dns_overrides, DnsOverrideGuard};
pub use eval::{eval_pac_directive, eval_pac_directive_with_dns};

/// A single parsed directive entry from a PAC return string (preserving failover order).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PacDirective {
    Direct,
    Proxy(String),
}

impl PacDirective {
    pub fn as_proxy_url(&self) -> Option<&str> {
        match self {
            Self::Direct => None,
            Self::Proxy(url) => Some(url.as_str()),
        }
    }
}

/// Load PAC script text from a local file path, `file://` URI, or `http(s)://` URL.
pub fn load_pac_script_blocking(source: &str) -> Option<String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("file://") {
        let decoded = rest.trim_start_matches("localhost");
        return std::fs::read_to_string(decoded).ok();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let url_owned = trimmed.to_string();
        return std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .ok()?;
            rt.block_on(async move {
                let client = reqwest::Client::builder()
                    .no_proxy()
                    .timeout(std::time::Duration::from_secs(5))
                    .build()
                    .ok()?;
                client.get(&url_owned).send().await.ok()?.text().await.ok()
            })
        })
        .join()
        .ok()
        .flatten();
    }
    let path = Path::new(trimmed);
    if path.exists() {
        std::fs::read_to_string(path).ok()
    } else {
        None
    }
}

/// Async PAC script loader for use inside Tokio tasks without blocking executor threads.
pub async fn load_pac_script_async(source: &str) -> Option<String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("file://") {
        let decoded = rest.trim_start_matches("localhost").to_string();
        return tokio::fs::read_to_string(decoded).await.ok();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .ok()?;
        return client.get(trimmed).send().await.ok()?.text().await.ok();
    }
    let path = Path::new(trimmed);
    if path.exists() {
        tokio::fs::read_to_string(path).await.ok()
    } else {
        None
    }
}

/// Detect OS-configured PAC URL via `adm-platform` (Windows / macOS / Linux GNOME & KDE).
pub fn detect_system_pac_url() -> Option<String> {
    adm_platform::detect_system_pac_url()
}

/// Parse ALL semicolon-separated PAC directives in priority order (supporting failover).
pub fn parse_pac_directives(result: &str) -> Vec<PacDirective> {
    let mut out = Vec::new();
    for part in result.split(';') {
        let mut tokens = part.trim().split_whitespace();
        let Some(kind) = tokens.next() else {
            continue;
        };
        match kind.to_ascii_uppercase().as_str() {
            "DIRECT" => {
                if !out.contains(&PacDirective::Direct) {
                    out.push(PacDirective::Direct);
                }
            }
            "PROXY" | "HTTP" => {
                if let Some(hp) = tokens.next() {
                    let url = if hp.contains("://") {
                        hp.to_string()
                    } else {
                        format!("http://{hp}")
                    };
                    let dir = PacDirective::Proxy(url);
                    if !out.contains(&dir) {
                        out.push(dir);
                    }
                }
            }
            "HTTPS" => {
                if let Some(hp) = tokens.next() {
                    let url = if hp.contains("://") {
                        hp.to_string()
                    } else {
                        format!("https://{hp}")
                    };
                    let dir = PacDirective::Proxy(url);
                    if !out.contains(&dir) {
                        out.push(dir);
                    }
                }
            }
            "SOCKS" | "SOCKS4" | "SOCKS5" => {
                if let Some(hp) = tokens.next() {
                    let url = if hp.contains("://") {
                        hp.to_string()
                    } else {
                        format!("socks5h://{hp}")
                    };
                    let dir = PacDirective::Proxy(url);
                    if !out.contains(&dir) {
                        out.push(dir);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Parse a PAC directive string into the first `reqwest`-compatible proxy URL (`None` = `DIRECT`).
pub fn parse_pac_directive(result: &str) -> Option<String> {
    match parse_pac_directives(result).into_iter().next() {
        Some(PacDirective::Proxy(url)) => Some(url),
        _ => None,
    }
}

/// Evaluate a PAC script's `FindProxyForURL(url, host)` and return ALL parsed directives in failover order.
pub fn evaluate_pac_directives(script: &str, url: &str, host: &str) -> Vec<PacDirective> {
    let Some(directive) = eval_pac_directive(script, url, host) else {
        return Vec::new();
    };
    parse_pac_directives(&directive)
}

/// Evaluate a PAC script with scoped DNS overrides and return ALL parsed directives in failover order.
pub fn evaluate_pac_directives_with_dns(
    script: &str,
    url: &str,
    host: &str,
    dns_overrides: HashMap<String, Option<String>>,
) -> Vec<PacDirective> {
    let Some(directive) = eval_pac_directive_with_dns(script, url, host, dns_overrides) else {
        return Vec::new();
    };
    parse_pac_directives(&directive)
}

/// Evaluate a PAC script's `FindProxyForURL(url, host)` and return the primary proxy URL (`None` = `DIRECT`).
pub fn evaluate_pac_script(script: &str, url: &str, host: &str) -> Option<String> {
    let directive = eval_pac_directive(script, url, host)?;
    parse_pac_directive(&directive)
}

/// Standard PAC wildcard glob matching (`*` matches 0+ chars, `?` matches 1 char).
pub fn sh_exp_match(text: &str, pattern: &str) -> bool {
    let t = text.as_bytes();
    let p = pattern.as_bytes();
    let (mut ti, mut pi) = (0usize, 0usize);
    let (mut star_p, mut match_t) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi].eq_ignore_ascii_case(&t[ti])) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_p = Some(pi);
            match_t = ti;
            pi += 1;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            match_t += 1;
            ti = match_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn dns_domain_is(host: &str, domain: &str) -> bool {
    host.to_ascii_lowercase()
        .ends_with(&domain.to_ascii_lowercase())
}

pub fn is_plain_host_name(host: &str) -> bool {
    !host.contains('.')
}

pub fn local_host_or_domain_is(host: &str, hostdom: &str) -> bool {
    let h = host.to_ascii_lowercase();
    let d = hostdom.to_ascii_lowercase();
    h == d || d.starts_with(&format!("{h}."))
}

pub fn dns_domain_levels(host: &str) -> usize {
    host.bytes().filter(|&b| b == b'.').count()
}

pub fn is_in_net(host: &str, pattern: &str, mask: &str) -> bool {
    let (Ok(h), Ok(p), Ok(m)) = (
        host.parse::<Ipv4Addr>(),
        pattern.parse::<Ipv4Addr>(),
        mask.parse::<Ipv4Addr>(),
    ) else {
        return false;
    };
    (u32::from(h) & u32::from(m)) == (u32::from(p) & u32::from(m))
}
