//! Batch Pattern wildcard expansion (`[001-100]`, `[a-z]`, optional `:step`)
//! and `.txt` / IDM `.ef2` batch list import/export.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;
use url::Url;

pub const DEFAULT_MAX_BATCH_ITEMS: usize = 10_000;

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchTransferEntry {
    pub url: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
}

impl fmt::Debug for BatchTransferEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BatchTransferEntry")
            .field("url", &self.url)
            .field("filename", &self.filename)
            .field("referer", &self.referer)
            .field(
                "cookies",
                &self.cookies.as_deref().map(|c| if c.is_empty() { "" } else { "[REDACTED]" }),
            )
            .field("user_agent", &self.user_agent)
            .field("username", &self.username)
            .field(
                "password",
                &self.password.as_deref().map(|p| if p.is_empty() { "" } else { "[REDACTED]" }),
            )
            .field("description", &self.description)
            .field("headers_count", &self.headers.len())
            .finish()
    }
}

enum TemplatePart {
    Literal(String),
    Range(Vec<String>),
}

/// Expand a Batch Pattern URL template containing one or more `[start-end]` or `[start-end:step]`
/// numeric (with leading-zero preservation) or single-letter ranges.
pub fn expand_batch_pattern(template: &str, max_items: usize) -> Result<Vec<String>, String> {
    let input = template.trim();
    if input.is_empty() {
        return Err("batch pattern cannot be empty".into());
    }
    let cap = max_items.max(1);
    let mut parts: Vec<TemplatePart> = Vec::new();
    let mut cursor = 0usize;
    let bytes = input.as_bytes();
    let mut has_range = false;

    while cursor < bytes.len() {
        if bytes[cursor] == b'[' {
            let Some(close_rel) = input[cursor + 1..].find(']') else {
                return Err(format!("unclosed '[' at byte offset {cursor}"));
            };
            let close_idx = cursor + 1 + close_rel;
            let spec = &input[cursor + 1..close_idx];
            let values = parse_range_spec(spec, cap)?;
            has_range = true;
            parts.push(TemplatePart::Range(values));
            cursor = close_idx + 1;
        } else if bytes[cursor] == b']' {
            return Err(format!("unexpected ']' at byte offset {cursor}"));
        } else {
            let next_bracket = input[cursor..]
                .find(['[', ']'])
                .map(|off| cursor + off)
                .unwrap_or(bytes.len());
            parts.push(TemplatePart::Literal(input[cursor..next_bracket].to_string()));
            cursor = next_bracket;
        }
    }

    if !has_range {
        return Ok(vec![input.to_string()]);
    }

    // Check Cartesian product cardinality before allocating.
    let mut total: usize = 1;
    for part in &parts {
        if let TemplatePart::Range(vals) = part {
            total = total
                .checked_mul(vals.len())
                .filter(|&n| n <= cap)
                .ok_or_else(|| format!("batch expansion exceeds maximum limit of {cap} items"))?;
        }
    }

    let mut acc = vec![String::new()];
    for part in parts {
        match part {
            TemplatePart::Literal(lit) => {
                for s in &mut acc {
                    s.push_str(&lit);
                }
            }
            TemplatePart::Range(vals) => {
                let mut next = Vec::with_capacity(acc.len() * vals.len());
                for prefix in &acc {
                    for val in &vals {
                        let mut combined = String::with_capacity(prefix.len() + val.len());
                        combined.push_str(prefix);
                        combined.push_str(val);
                        next.push(combined);
                    }
                }
                acc = next;
            }
        }
    }
    Ok(acc)
}

fn parse_range_spec(spec: &str, max_items: usize) -> Result<Vec<String>, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("empty range '[]'".into());
    }
    let (range_part, step_part) = match trimmed.split_once(':') {
        Some((r, s)) => (r.trim(), Some(s.trim())),
        None => (trimmed, None),
    };
    let Some((start_raw, end_raw)) = range_part.split_once('-') else {
        return Err(format!("invalid range '[{trimmed}]': expected start-end"));
    };
    let start_s = start_raw.trim();
    let end_s = end_raw.trim();
    if start_s.is_empty() || end_s.is_empty() {
        return Err(format!("invalid range '[{trimmed}]': missing start or end"));
    }

    let step: usize = match step_part {
        Some(s) => s
            .parse::<usize>()
            .ok()
            .filter(|&v| v > 0)
            .ok_or_else(|| format!("invalid step '{s}' in '[{trimmed}]' (must be >= 1)"))?,
        None => 1,
    };

    // Numeric range (with leading-zero width preservation)
    if start_s.bytes().all(|b| b.is_ascii_digit()) && end_s.bytes().all(|b| b.is_ascii_digit()) {
        let start = start_s
            .parse::<u64>()
            .map_err(|_| format!("numeric overflow in '[{trimmed}]'"))?;
        let end = end_s
            .parse::<u64>()
            .map_err(|_| format!("numeric overflow in '[{trimmed}]'"))?;
        if start > end {
            return Err(format!(
                "reversed numeric range '[{trimmed}]': start ({start}) > end ({end})"
            ));
        }
        let count: u128 = ((end as u128 - start as u128) / step as u128) + 1;
        if count > max_items as u128 {
            return Err(format!(
                "range '[{trimmed}]' expands to {count} items, exceeding limit {max_items}"
            ));
        }
        let pad_width = if start_s.starts_with('0') && start_s.len() > 1 {
            start_s.len()
        } else {
            0
        };
        let mut out = Vec::with_capacity(count as usize);
        let mut cur = start;
        loop {
            if pad_width > 0 {
                out.push(format!("{cur:0width$}", width = pad_width));
            } else {
                out.push(cur.to_string());
            }
            match cur.checked_add(step as u64) {
                Some(next) if next <= end => cur = next,
                _ => break,
            }
        }
        return Ok(out);
    }

    // Single ASCII letter range (`[a-z]` or `[A-Z]`)
    if start_s.len() == 1 && end_s.len() == 1 {
        let sc = start_s.as_bytes()[0];
        let ec = end_s.as_bytes()[0];
        let same_lower = sc.is_ascii_lowercase() && ec.is_ascii_lowercase();
        let same_upper = sc.is_ascii_uppercase() && ec.is_ascii_uppercase();
        if same_lower || same_upper {
            if sc > ec {
                return Err(format!("reversed letter range '[{trimmed}]'"));
            }
            let mut out = Vec::new();
            let mut cur = sc as usize;
            let end_u = ec as usize;
            loop {
                out.push((cur as u8 as char).to_string());
                match cur.checked_add(step) {
                    Some(next) if next <= end_u => cur = next,
                    _ => break,
                }
            }
            return Ok(out);
        }
    }

    Err(format!(
        "invalid range '[{trimmed}]': expected digits (e.g. 001-100) or single-case letters (e.g. a-z)"
    ))
}

/// Parse plain-text `.txt` URL list (one HTTP(S)/FTP(S) URL per line, ignoring empty lines & `#` comments).
pub fn parse_txt_urls(content: &str) -> Vec<BatchTransferEntry> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("ftp://")
            || lower.starts_with("ftps://")
        {
            out.push(BatchTransferEntry {
                url: trimmed.to_string(),
                ..Default::default()
            });
        }
    }
    out
}

pub fn serialize_txt_urls(entries: &[BatchTransferEntry]) -> String {
    let mut out = String::new();
    for e in entries {
        let u = e.url.trim();
        if !u.is_empty() {
            out.push_str(u);
            out.push('\n');
        }
    }
    out
}

/// Parse IDM `.ef2` batch export format (`< ... >` blocks containing URL and optional metadata fields).
pub fn parse_ef2(content: &str) -> Result<Vec<BatchTransferEntry>, String> {
    let mut entries = Vec::new();
    let mut in_block = false;
    let mut current = BatchTransferEntry::default();

    for (line_no, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "<" {
            if in_block {
                return Err(format!("nested '<' at line {}", line_no + 1));
            }
            in_block = true;
            current = BatchTransferEntry::default();
            continue;
        }
        if line == ">" {
            if !in_block {
                return Err(format!("unexpected '>' at line {}", line_no + 1));
            }
            in_block = false;
            if !current.url.is_empty() {
                entries.push(std::mem::take(&mut current));
            }
            continue;
        }
        if !in_block {
            continue;
        }

        if current.url.is_empty() {
            current.url = line.to_string();
            continue;
        }

        if let Some((key, val)) = line.split_once(':') {
            let k = key.trim().to_ascii_lowercase();
            let v = val.trim().to_string();
            if v.is_empty() {
                continue;
            }
            match k.as_str() {
                "referer" => current.referer = Some(v),
                "cookie" | "cookies" => current.cookies = Some(v),
                "user-agent" => current.user_agent = Some(v),
                "username" | "user" => current.username = Some(v),
                "password" | "pass" => current.password = Some(v),
                "description" => current.description = Some(v),
                "filename" => current.filename = Some(v),
                _ => {
                    current.headers.insert(key.trim().to_string(), v);
                }
            }
        }
    }

    if in_block {
        return Err("unterminated '<' block in .ef2 file".into());
    }
    Ok(entries)
}

fn sanitize_ef2_value(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ").trim().to_string()
}

fn sanitize_ef2_key(raw: &str) -> String {
    raw.replace(['\r', '\n', ':'], "").trim().to_string()
}

fn is_reserved_ef2_key(lower_key: &str) -> bool {
    matches!(
        lower_key,
        "referer"
            | "cookie"
            | "cookies"
            | "user-agent"
            | "authorization"
            | "username"
            | "user"
            | "password"
            | "pass"
            | "description"
            | "filename"
    )
}

/// Serialize entries to canonical IDM `.ef2` format.
pub fn serialize_ef2(entries: &[BatchTransferEntry]) -> String {
    let mut out = String::new();
    for e in entries {
        let u = e.url.replace(['\r', '\n'], "");
        let u = u.trim();
        if u.is_empty() {
            continue;
        }
        out.push_str("<\n");
        out.push_str(u);
        out.push('\n');
        if let Some(f) = e.filename.as_deref().map(sanitize_ef2_value).filter(|s| !s.is_empty()) {
            out.push_str(&format!("filename: {f}\n"));
        }
        if let Some(r) = e.referer.as_deref().map(sanitize_ef2_value).filter(|s| !s.is_empty()) {
            out.push_str(&format!("referer: {r}\n"));
        }
        if let Some(c) = e.cookies.as_deref().map(sanitize_ef2_value).filter(|s| !s.is_empty()) {
            out.push_str(&format!("cookie: {c}\n"));
        }
        if let Some(ua) = e.user_agent.as_deref().map(sanitize_ef2_value).filter(|s| !s.is_empty()) {
            out.push_str(&format!("User-Agent: {ua}\n"));
        }
        if let Some(user) = e.username.as_deref().map(sanitize_ef2_value).filter(|s| !s.is_empty()) {
            out.push_str(&format!("username: {user}\n"));
        }
        if let Some(pass) = e.password.as_deref().map(sanitize_ef2_value).filter(|s| !s.is_empty()) {
            out.push_str(&format!("password: {pass}\n"));
        }
        if let Some(desc) = e.description.as_deref().map(sanitize_ef2_value).filter(|s| !s.is_empty()) {
            out.push_str(&format!("description: {desc}\n"));
        }
        if !e.headers.is_empty() {
            let mut sorted: Vec<(&String, &String)> = e.headers.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            for (raw_k, raw_v) in sorted {
                let k = sanitize_ef2_key(raw_k);
                if k.is_empty() || is_reserved_ef2_key(&k.to_ascii_lowercase()) {
                    continue;
                }
                let v = sanitize_ef2_value(raw_v);
                if v.is_empty() {
                    continue;
                }
                out.push_str(&format!("{k}: {v}\n"));
            }
        }
        out.push_str(">\n");
    }
    out
}

/// Auto-detect `.ef2` vs `.txt` format from file extension or content markers.
pub fn parse_import_file(
    content: &str,
    filename_hint: Option<&str>,
) -> Result<Vec<BatchTransferEntry>, String> {
    let is_ef2_ext = filename_hint
        .map(|f| f.to_ascii_lowercase().ends_with(".ef2"))
        .unwrap_or(false);
    let looks_ef2 = content.lines().any(|l| l.trim() == "<");
    if is_ef2_ext || looks_ef2 {
        parse_ef2(content)
    } else {
        Ok(parse_txt_urls(content))
    }
}

/// Normalize an HTTP(S)/FTP(S) URL for duplicate detection (lowercases scheme/host, removes
/// default ports, strips client-side `#fragment`, preserves path and query parameters).
pub fn normalize_url_for_dedup(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(mut parsed) = Url::parse(trimmed) {
        parsed.set_fragment(None);
        return parsed.to_string();
    }
    trimmed.to_string()
}

/// Extract deduplicated downloadable HTTP(S)/FTP(S) entries from arbitrary clipboard text
/// (supports IDM `.ef2` blocks, line-separated URL lists, Markdown/HTML/prose with embedded URLs).
pub fn extract_clipboard_entries(text: &str) -> Vec<BatchTransferEntry> {
    if text.lines().any(|l| l.trim() == "<") {
        if let Ok(ef2_entries) = parse_ef2(text) {
            if !ef2_entries.is_empty() {
                let mut seen = HashSet::new();
                let mut out = Vec::new();
                for entry in ef2_entries {
                    let key = normalize_url_for_dedup(&entry.url);
                    if !key.is_empty() && seen.insert(key) {
                        out.push(entry);
                    }
                }
                return out;
            }
        }
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'')) {
        let lower = token.to_ascii_lowercase();
        let scheme_pos = ["https://", "http://", "ftps://", "ftp://"]
            .iter()
            .filter_map(|s| lower.find(s))
            .min();
        let Some(pos) = scheme_pos else {
            continue;
        };
        let candidate = token[pos..].trim_end_matches([')', ']', '}', ',', '.', ';', '!', '?']);
        if let Ok(parsed) = Url::parse(candidate) {
            if matches!(parsed.scheme(), "http" | "https" | "ftp" | "ftps")
                && parsed.host_str().is_some()
            {
                let normalized = normalize_url_for_dedup(parsed.as_str());
                if seen.insert(normalized) {
                    out.push(BatchTransferEntry {
                        url: parsed.to_string(),
                        ..Default::default()
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "batch_io_tests.rs"]
mod tests;
