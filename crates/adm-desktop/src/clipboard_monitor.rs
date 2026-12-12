#[cfg(test)]
#[path = "clipboard_monitor_tests.rs"]
mod tests;

use adm_ipc::batch_io::normalize_url_for_dedup;
use adm_ipc::MessageBody;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;
use tokio::sync::watch;
use url::Url;

use crate::app::IpcHandle;
use crate::native_ops::extract_urls_from_drop_text;
use crate::state::DesktopState;
use crate::window_ops::read_clipboard_text;

pub const DEFAULT_MAX_SEEN_CLIPBOARD_URLS: usize = 512;
pub const DEFAULT_CLIPBOARD_POLL_INTERVAL: Duration = Duration::from_millis(600);

/// Pure baseline-suppressing, extension/wildcard-filtering, bounded-FIFO clipboard URL filter.
#[derive(Debug, Clone)]
pub struct ClipboardFilter {
    max_seen: usize,
    baseline_ready: bool,
    last_seen_raw: Option<String>,
    seen_set: HashSet<String>,
    seen_order: VecDeque<String>,
}

impl Default for ClipboardFilter {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SEEN_CLIPBOARD_URLS)
    }
}

impl ClipboardFilter {
    pub fn new(max_seen: usize) -> Self {
        Self {
            max_seen: max_seen.max(1),
            baseline_ready: false,
            last_seen_raw: None,
            seen_set: HashSet::new(),
            seen_order: VecDeque::new(),
        }
    }

    pub fn seen_len(&self) -> usize {
        self.seen_set.len()
    }

    pub fn reset(&mut self) {
        self.baseline_ready = false;
        self.last_seen_raw = None;
        self.seen_set.clear();
        self.seen_order.clear();
    }

    /// Observe a clipboard sample under current settings and return newly matched URLs.
    /// The very first sample after enabling always establishes a baseline and never emits.
    pub fn observe(
        &mut self,
        enabled: bool,
        raw_text: Option<&str>,
        capture_extensions: &[String],
        excluded_domains: &[String],
    ) -> Vec<String> {
        if !enabled {
            self.baseline_ready = false;
            self.last_seen_raw = None;
            return Vec::new();
        }
        let Some(text) = raw_text else {
            return Vec::new();
        };
        let trimmed = text.trim();

        if !self.baseline_ready {
            self.baseline_ready = true;
            self.last_seen_raw = Some(trimmed.to_string());
            return Vec::new();
        }

        if trimmed.is_empty() || self.last_seen_raw.as_deref() == Some(trimmed) {
            return Vec::new();
        }
        self.last_seen_raw = Some(trimmed.to_string());

        let normalized_exts: HashSet<String> = capture_extensions
            .iter()
            .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .collect();
        if normalized_exts.is_empty() {
            return Vec::new();
        }
        let allow_all = normalized_exts.contains("*");

        let mut matched = Vec::new();
        for url in extract_urls_from_drop_text(trimmed) {
            let dedup_key = normalize_url_for_dedup(&url);
            if self.seen_set.contains(&dedup_key) {
                continue;
            }
            if is_excluded_url(&url, excluded_domains) {
                continue;
            }
            if !allow_all {
                let Some(ext) = extract_url_extension(&url) else {
                    continue;
                };
                if !normalized_exts.contains(&ext) {
                    continue;
                }
            }
            self.remember(dedup_key);
            matched.push(url);
        }
        matched
    }

    fn remember(&mut self, key: String) {
        if self.seen_set.contains(&key) {
            return;
        }
        while self.seen_set.len() >= self.max_seen {
            if let Some(oldest) = self.seen_order.pop_front() {
                self.seen_set.remove(&oldest);
            } else {
                break;
            }
        }
        self.seen_set.insert(key.clone());
        self.seen_order.push_back(key);
    }
}

/// Match a URL against exact domains, subdomain wildcards (`*.corp.local`), full scheme+path
/// wildcards (`https://host/path/*.bin`), host+path (`*.cdn.net/private/*`), path-only
/// (`/secret/*`), or any-host (`*/ads/*.mp4`).
pub fn matches_url_wildcard(url_str: &str, pattern: &str) -> bool {
    let raw_url = url_str.trim();
    let pat = pattern.trim();
    if raw_url.is_empty() || pat.is_empty() {
        return false;
    }
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    if pat == "*" {
        return true;
    }
    let Some(host_raw) = parsed.host_str() else {
        return false;
    };
    let host = host_raw.to_ascii_lowercase();

    if !pat.contains('/') && !pat.contains("://") {
        return matches_domain_pattern(&host, pat);
    }

    let host_port = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.clone(),
    };
    let path = parsed.path();
    let path_with_query = match parsed.query() {
        Some(q) => format!("{path}?{q}"),
        None => path.to_string(),
    };
    let origin_and_path = format!("{}://{host_port}{path}", parsed.scheme().to_ascii_lowercase());
    let origin_and_path_query = format!(
        "{}://{host_port}{path_with_query}",
        parsed.scheme().to_ascii_lowercase()
    );

    if let Some(scheme_idx) = pat.find("://") {
        let after_scheme = &pat[scheme_idx + 3..];
        let normalized = match after_scheme.find('/') {
            Some(slash) => format!(
                "{}{}",
                pat[..scheme_idx + 3 + slash].to_ascii_lowercase(),
                &after_scheme[slash..]
            ),
            None => pat.to_ascii_lowercase(),
        };
        return glob_match(&normalized, &origin_and_path)
            || glob_match(&normalized, &origin_and_path_query);
    }

    if pat.starts_with('/') {
        return glob_match(pat, path) || glob_match(pat, &path_with_query);
    }

    if pat.starts_with("*/") {
        return glob_match(pat, &origin_and_path)
            || glob_match(pat, &origin_and_path_query)
            || glob_match(pat, path)
            || glob_match(pat, &path_with_query);
    }

    if let Some(slash_idx) = pat.find('/') {
        let host_pat = pat[..slash_idx].trim();
        let path_pat = &pat[slash_idx..];
        let host_ok = if host_pat.contains('*') && !host_pat.starts_with("*.") && host_pat != "*" {
            glob_match(&host_pat.to_ascii_lowercase(), &host)
        } else {
            matches_domain_pattern(&host, host_pat)
        };
        if !host_ok {
            return false;
        }
        return glob_match(path_pat, path) || glob_match(path_pat, &path_with_query);
    }

    false
}

pub fn is_excluded_url(url_str: &str, excluded_patterns: &[String]) -> bool {
    !url_str.is_empty()
        && excluded_patterns
            .iter()
            .any(|pat| matches_url_wildcard(url_str, pat))
}

pub fn extract_url_extension(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https" | "ftp" | "ftps") || parsed.host_str().is_none()
    {
        return None;
    }
    let last_seg = parsed.path().split('/').rfind(|s| !s.is_empty())?;
    let dot = last_seg.rfind('.')?;
    if dot == 0 || dot + 1 >= last_seg.len() {
        return None;
    }
    let ext = &last_seg[dot + 1..];
    if ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Some(ext.to_ascii_lowercase())
    } else {
        None
    }
}

fn matches_domain_pattern(host: &str, pattern: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let p = pattern.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() || p.is_empty() {
        return false;
    }
    if p == "*" {
        return true;
    }
    if let Some(suffix) = p.strip_prefix("*.") {
        if suffix.is_empty() {
            return false;
        }
        return h.len() > suffix.len() && h.ends_with(&format!(".{suffix}"));
    }
    h == p
}

/// Linear wildcard matcher supporting `*` (0+ chars) and `?` (single char).
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Background async task polling the OS clipboard when `settings.clipboard_monitor_enabled == true`.
pub async fn run_clipboard_monitor_loop(
    mut state_rx: watch::Receiver<DesktopState>,
    ipc: IpcHandle,
) {
    let mut filter = ClipboardFilter::default();

    loop {
        let (enabled, capture_exts, excluded) = {
            let st = state_rx.borrow();
            (
                st.settings.clipboard_monitor_enabled,
                st.settings.capture_extensions.clone(),
                st.settings.excluded_domains.clone(),
            )
        };

        if !enabled {
            filter.observe(false, None, &[], &[]);
            if state_rx.changed().await.is_err() {
                return;
            }
            continue;
        }

        let sample = tokio::task::spawn_blocking(read_clipboard_text)
            .await
            .ok()
            .flatten();

        let matched = filter.observe(true, sample.as_deref(), &capture_exts, &excluded);
        for url in matched {
            ipc.send(MessageBody::OfferDownload {
                browser_download_id: None,
                url,
                final_url: None,
                filename: None,
                mime: None,
                file_size: None,
                referer: None,
                cookies: None,
                user_agent: None,
                headers: HashMap::new(),
                method: Some("GET".to_string()),
                post_body_b64: None,
                proxy_override: None,
                media_selection: None,
                remux_backend: None,
            });
        }

        tokio::select! {
            _ = tokio::time::sleep(DEFAULT_CLIPBOARD_POLL_INTERVAL) => {}
            changed = state_rx.changed() => {
                if changed.is_err() {
                    return;
                }
            }
        }
    }
}
