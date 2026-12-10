#[cfg(any(test, all(unix, not(target_os = "macos"))))]
use super::ensure_scheme;
#[cfg(windows)]
use super::normalize_proxy_url;

pub(super) fn detect_os_manual_proxy() -> Option<(String, &'static str)> {
    if let Some(win) = read_windows_system_proxy() {
        return Some((win, "windows-registry"));
    }
    if let Some(macos) = read_macos_system_proxy() {
        return Some((macos, "macos-system-proxy"));
    }
    if let Some(linux) = read_linux_system_proxy() {
        return Some((linux, "linux-system-proxy"));
    }
    None
}

pub(super) fn parse_no_proxy_entries(raw: &str) -> Vec<String> {
    raw.split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|entry| {
            if !entry.starts_with('[') && entry.matches(':').count() == 1 {
                entry.split_once(':').map(|(h, _)| h).unwrap_or(entry)
            } else {
                entry
            }
            .to_string()
        })
        .collect()
}

pub(super) fn env_no_proxy_entries() -> Vec<String> {
    let mut out = Vec::new();
    for var in ["NO_PROXY", "no_proxy"] {
        if let Ok(val) = std::env::var(var) {
            out.extend(parse_no_proxy_entries(&val));
        }
    }
    out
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

#[cfg(any(test, target_os = "macos"))]
pub(super) fn parse_macos_scutil_proxy(text: &str) -> Option<String> {
    let mut https_enabled = false;
    let mut https_host = None;
    let mut https_port = None;
    let mut http_enabled = false;
    let mut http_host = None;
    let mut http_port = None;
    let mut socks_enabled = false;
    let mut socks_host = None;
    let mut socks_port = None;

    for line in text.lines() {
        let Some((k, v)) = line.trim().split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "HTTPSEnable" => https_enabled = val == "1",
            "HTTPSProxy" if !val.is_empty() => https_host = Some(val.to_string()),
            "HTTPSPort" if !val.is_empty() => https_port = Some(val.to_string()),
            "HTTPEnable" => http_enabled = val == "1",
            "HTTPProxy" if !val.is_empty() => http_host = Some(val.to_string()),
            "HTTPPort" if !val.is_empty() => http_port = Some(val.to_string()),
            "SOCKSEnable" => socks_enabled = val == "1",
            "SOCKSProxy" if !val.is_empty() => socks_host = Some(val.to_string()),
            "SOCKSPort" if !val.is_empty() => socks_port = Some(val.to_string()),
            _ => {}
        }
    }

    let format_url = |scheme: &str, host: Option<String>, port: Option<String>| -> Option<String> {
        let h = host?;
        match port.filter(|p| !p.is_empty() && p != "0") {
            Some(p) => Some(format!("{scheme}://{h}:{p}")),
            None => Some(format!("{scheme}://{h}")),
        }
    };

    if https_enabled {
        if let Some(u) = format_url("http", https_host, https_port) {
            return Some(u);
        }
    }
    if http_enabled {
        if let Some(u) = format_url("http", http_host, http_port) {
            return Some(u);
        }
    }
    if socks_enabled {
        if let Some(u) = format_url("socks5h", socks_host, socks_port) {
            return Some(u);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn read_macos_system_proxy() -> Option<String> {
    let out = std::process::Command::new("scutil")
        .arg("--proxy")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_macos_scutil_proxy(&text)
}

#[cfg(not(target_os = "macos"))]
fn read_macos_system_proxy() -> Option<String> {
    None
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
pub(super) fn parse_kde_manual_proxy(text: &str) -> Option<String> {
    let mut manual_mode = false;
    let mut https_proxy = None;
    let mut http_proxy = None;
    let mut socks_proxy = None;
    for line in text.lines() {
        let t = line.trim();
        if t == "ProxyType=1" {
            manual_mode = true;
        } else if let Some(val) = t.strip_prefix("httpsProxy=") {
            https_proxy = parse_kde_proxy_value(val, "http");
        } else if let Some(val) = t.strip_prefix("httpProxy=") {
            http_proxy = parse_kde_proxy_value(val, "http");
        } else if let Some(val) = t.strip_prefix("socksProxy=") {
            socks_proxy = parse_kde_proxy_value(val, "socks5h");
        }
    }
    if manual_mode {
        https_proxy.or(http_proxy).or(socks_proxy)
    } else {
        None
    }
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn parse_kde_proxy_value(raw: &str, default_scheme: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() == 2 && !parts[0].contains(':') {
        Some(ensure_scheme(
            &format!("{}:{}", parts[0], parts[1]),
            default_scheme,
        ))
    } else if parts.len() == 2 && parts[0].contains("://") {
        let host = parts[0].trim_end_matches('/');
        Some(format!("{host}:{}", parts[1]))
    } else {
        Some(ensure_scheme(parts[0], default_scheme))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read_linux_system_proxy() -> Option<String> {
    use std::process::Command;
    let gsettings = |schema: &str, key: &str| -> Option<String> {
        let out = Command::new("gsettings")
            .args(["get", schema, key])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_matches(['\'', '"'])
            .to_string();
        (!s.is_empty()).then_some(s)
    };
    if gsettings("org.gnome.system.proxy", "mode").as_deref() == Some("manual") {
        for (sub, scheme) in [("https", "http"), ("http", "http"), ("socks", "socks5h")] {
            let schema = format!("org.gnome.system.proxy.{sub}");
            if let Some(host) = gsettings(&schema, "host") {
                let port = gsettings(&schema, "port").filter(|p| p != "0");
                let raw = match port {
                    Some(p) => format!("{host}:{p}"),
                    None => host,
                };
                return Some(ensure_scheme(&raw, scheme));
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let kio = std::path::PathBuf::from(home).join(".config/kioslaverc");
        if let Ok(text) = std::fs::read_to_string(kio) {
            if let Some(u) = parse_kde_manual_proxy(&text) {
                return Some(u);
            }
        }
    }
    None
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn read_linux_system_proxy() -> Option<String> {
    None
}
