use adm_ipc::{AppSettings, MessageBody};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use url::Url;

use crate::i18n::tr;
use crate::ipc_client::DaemonClient;

const MAX_PROCESSED_HISTORY: usize = 512;

/// Match a hostname against an exact domain or wildcard (`*.example.com`).
pub fn matches_domain_pattern(host: &str, pattern: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let pat = pattern.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || pat.is_empty() {
        return false;
    }
    if let Some(suffix) = pat.strip_prefix("*.") {
        if suffix.is_empty() {
            return false;
        }
        host.len() > suffix.len()
            && host.ends_with(suffix)
            && host.as_bytes()[host.len() - suffix.len() - 1] == b'.'
    } else {
        host == pat
    }
}

pub fn is_excluded_domain(host: &str, excluded_domains: &[String]) -> bool {
    excluded_domains
        .iter()
        .any(|pat| matches_domain_pattern(host, pat))
}

/// Extract lowercase file extension from a supported HTTP(S)/FTP(S) URL.
pub fn extract_url_extension(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https" | "ftp" | "ftps") {
        return None;
    }
    let last_seg = parsed.path_segments()?.next_back()?;
    let dot = last_seg.rfind('.')?;
    if dot == 0 || dot + 1 >= last_seg.len() {
        return None;
    }
    let ext = &last_seg[dot + 1..];
    if ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        Some(ext.to_ascii_lowercase())
    } else {
        None
    }
}

/// Extract deduplicated HTTP(S)/FTP(S) URLs from arbitrary dropped/copied text (or `.url`/`.webloc` content).
pub fn extract_urls_from_text(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for token in text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'')) {
        let lower = token.to_ascii_lowercase();
        let scheme_pos = ["https://", "http://", "ftps://", "ftp://"]
            .iter()
            .filter_map(|s| lower.find(s))
            .min();
        let Some(pos) = scheme_pos else {
            continue;
        };
        let candidate = token[pos..]
            .trim_end_matches([')', ']', '}', ',', '.', ';', '!', '?']);
        if let Ok(parsed) = Url::parse(candidate) {
            if parsed.host_str().is_some() {
                let normalized = parsed.to_string();
                if seen.insert(normalized.clone()) {
                    out.push(normalized);
                }
            }
        }
    }
    out
}

pub struct ClipboardMonitorState {
    clipboard: Option<arboard::Clipboard>,
    last_poll: Instant,
    was_enabled: bool,
    last_seen_raw: Option<String>,
    processed_urls: HashSet<String>,
}

impl Default for ClipboardMonitorState {
    fn default() -> Self {
        Self {
            clipboard: None,
            last_poll: Instant::now() - Duration::from_secs(2),
            was_enabled: false,
            last_seen_raw: None,
            processed_urls: HashSet::new(),
        }
    }
}

impl ClipboardMonitorState {
    /// Pure rule evaluator for unit testing and live polling.
    pub fn evaluate_clipboard_text(
        &mut self,
        text: &str,
        capture_extensions: &[String],
        excluded_domains: &[String],
    ) -> Vec<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() || self.last_seen_raw.as_deref() == Some(trimmed) {
            return Vec::new();
        }
        self.last_seen_raw = Some(trimmed.to_string());

        let ext_set: HashSet<String> = capture_extensions
            .iter()
            .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .collect();

        let mut matched = Vec::new();
        for url in extract_urls_from_text(trimmed) {
            if self.processed_urls.contains(&url) {
                continue;
            }
            let Ok(parsed) = Url::parse(&url) else {
                continue;
            };
            let host = parsed.host_str().unwrap_or("");
            if is_excluded_domain(host, excluded_domains) {
                continue;
            }
            let Some(ext) = extract_url_extension(&url) else {
                continue;
            };
            if !ext_set.contains(&ext) {
                continue;
            }
            if self.processed_urls.len() >= MAX_PROCESSED_HISTORY {
                self.processed_urls.clear();
            }
            self.processed_urls.insert(url.clone());
            matched.push(url);
        }
        matched
    }

    /// Poll OS clipboard on a gentle interval (~600ms) when enabled and dispatch Download Offers.
    pub fn poll(&mut self, settings: &AppSettings, client: &DaemonClient) {
        if !settings.clipboard_monitor_enabled {
            self.was_enabled = false;
            return;
        }
        if self.last_poll.elapsed() < Duration::from_millis(600) {
            return;
        }
        self.last_poll = Instant::now();

        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let Some(cb) = self.clipboard.as_mut() else {
            return;
        };
        let Ok(text) = cb.get_text() else {
            return;
        };

        // Seed baseline on first poll after enabling so pre-existing clipboard contents don't pop up.
        if !self.was_enabled {
            self.was_enabled = true;
            self.last_seen_raw = Some(text.trim().to_string());
            return;
        }

        let urls = self.evaluate_clipboard_text(
            &text,
            &settings.capture_extensions,
            &settings.excluded_domains,
        );
        for url in urls {
            submit_offer(client, url);
        }
    }
}

#[derive(Default)]
pub struct DropTargetState {
    paste_buffer: String,
    last_feedback: Option<String>,
}

impl DropTargetState {
    /// Render the optional always-on-top compact desktop Drop Target floating window.
    /// Returns `true` if the user closed the drop target window (caller should disable the setting).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: &str,
        enabled: bool,
        client: &DaemonClient,
    ) -> bool {
        if !enabled {
            return false;
        }
        let s = tr(lang);
        let tray = &s.tray;
        let mut closed = false;
        let viewport_id = egui::ViewportId::from_hash_of("adm_drop_target_vp");
        let builder = egui::ViewportBuilder::default()
            .with_title(tray.drop_target_title.as_str())
            .with_inner_size([165.0, 130.0])
            .with_resizable(false)
            .with_always_on_top();

        ctx.show_viewport_immediate(viewport_id, builder, |vp_ctx, _class| {
            if vp_ctx.input(|i| i.viewport().close_requested()) {
                closed = true;
            }

            let mut dropped_urls: Vec<String> = Vec::new();
            let (dropped_files, pasted_texts) = vp_ctx.input(|i| {
                let pasted: Vec<String> = i
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Paste(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect();
                (i.raw.dropped_files.clone(), pasted)
            });

            for txt in pasted_texts {
                dropped_urls.extend(extract_urls_from_text(&txt));
            }
            for file in dropped_files {
                if let Some(bytes) = file.bytes {
                    let content = String::from_utf8_lossy(&bytes);
                    dropped_urls.extend(extract_urls_from_text(&content));
                } else if let Some(path) = file.path {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        dropped_urls.extend(extract_urls_from_text(&content));
                    }
                }
            }

            egui::CentralPanel::default().show(vp_ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.strong("⬇ ADM");
                    ui.small(tray.drop_target_hint.as_str());
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.paste_buffer)
                            .hint_text("https://...")
                            .desired_width(140.0),
                    );
                    if ui.small_button(tray.drop_target_add.as_str()).clicked() {
                        dropped_urls.extend(extract_urls_from_text(&self.paste_buffer));
                        self.paste_buffer.clear();
                    }
                    if let Some(fb) = &self.last_feedback {
                        ui.small(fb);
                    }
                });
            });

            if !dropped_urls.is_empty() {
                let mut seen = HashSet::new();
                let mut count = 0usize;
                for url in dropped_urls {
                    if seen.insert(url.clone()) {
                        submit_offer(client, url);
                        count += 1;
                    }
                }
                if count > 0 {
                    self.last_feedback = Some(format!("+{count}"));
                }
            }
        });

        closed
    }
}

fn submit_offer(client: &DaemonClient, url: String) {
    client.send(MessageBody::OfferDownload {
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
        method: None,
        post_body_b64: None,
        proxy_override: None,
    });
}

#[cfg(test)]
#[path = "clipboard_drop_tests.rs"]
mod tests;
