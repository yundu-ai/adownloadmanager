mod eval;

use std::net::Ipv4Addr;
use std::path::Path;

pub use eval::eval_pac_directive;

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

/// Detect OS-configured PAC URL (Windows `AutoConfigURL` registry or macOS `scutil --proxy`).
pub fn detect_system_pac_url() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
                "/v",
                "AutoConfigURL",
            ])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 && parts[0].eq_ignore_ascii_case("AutoConfigURL") {
                return Some(parts[2..].join(" "));
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("scutil")
            .arg("--proxy")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut enabled = false;
        let mut pac_url = None;
        for line in text.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                if key == "ProxyAutoConfigEnable" && val == "1" {
                    enabled = true;
                } else if key == "ProxyAutoConfigURLString" && !val.is_empty() {
                    pac_url = Some(val.to_string());
                }
            }
        }
        enabled.then_some(pac_url).flatten()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var("ADM_PAC_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
    }
}

/// Parse a PAC directive string (e.g. `"PROXY 127.0.0.1:8080; DIRECT"` or `"SOCKS5 10.0.0.1:1080"`)
/// into a normalized `reqwest`-compatible proxy URL (`None` = `DIRECT`).
pub fn parse_pac_directive(result: &str) -> Option<String> {
    for part in result.split(';') {
        let mut tokens = part.trim().split_whitespace();
        let Some(kind) = tokens.next() else {
            continue;
        };
        match kind.to_ascii_uppercase().as_str() {
            "DIRECT" => return None,
            "PROXY" | "HTTP" => {
                if let Some(hp) = tokens.next() {
                    return Some(format!("http://{hp}"));
                }
            }
            "HTTPS" => {
                if let Some(hp) = tokens.next() {
                    return Some(format!("https://{hp}"));
                }
            }
            "SOCKS" | "SOCKS4" | "SOCKS5" => {
                if let Some(hp) = tokens.next() {
                    return Some(format!("socks5h://{hp}"));
                }
            }
            _ => {}
        }
    }
    None
}

/// Evaluate a PAC script's `FindProxyForURL(url, host)` function and return the selected proxy URL (`None` = `DIRECT`).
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
