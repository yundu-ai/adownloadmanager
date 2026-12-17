use adm_ipc::DEFAULT_WS_PORT;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::Client;
use std::collections::HashMap;
use tokio::time::Duration;
use tracing::debug;

pub(crate) fn sanitize_task_filename(raw: &str) -> String {
    let clean = adm_core::probe::sanitize_filename(raw);
    if clean.is_empty() || clean == "." || clean == ".." {
        "download.bin".to_string()
    } else {
        clean
    }
}

pub fn is_media_manifest_url(url: &str) -> bool {
    let clean = url
        .split('?')
        .next()
        .unwrap_or(url)
        .split('#')
        .next()
        .unwrap_or(url);
    let lower = clean.to_ascii_lowercase();
    lower.ends_with(".m3u8") || lower.ends_with(".mpd")
}

pub(crate) fn has_explicit_media_container_ext(lower: &str) -> bool {
    [
        ".mp4", ".m4v", ".m4a", ".mkv", ".webm", ".flv", ".mov", ".avi", ".ogv", ".wmv", ".3gp",
        ".ts", ".m2ts", ".mp3", ".ogg", ".opus", ".aac", ".flac", ".wav",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

pub(crate) fn ensure_mp4_extension(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".m3u8") {
        format!("{}.mp4", &name[..name.len() - 5])
    } else if lower.ends_with(".mpd") || lower.ends_with(".m4s") {
        format!("{}.mp4", &name[..name.len() - 4])
    } else if has_explicit_media_container_ext(&lower) {
        name.to_string()
    } else {
        format!("{name}.mp4")
    }
}

pub(crate) fn media_mp4_name(url: &str) -> String {
    let base = infer_name_from_url(url);
    ensure_mp4_extension(&base)
}

pub(crate) fn infer_name_from_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.path_segments().and_then(|mut s| s.next_back()).map(str::to_string))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("download_{DEFAULT_WS_PORT}.bin"))
}

/// Extract a clean video filename (`<title>.mp4`) from an HTML document's `<title>`
/// or `<meta property="og:title" ...>` tag.
pub fn extract_html_title(html: &str) -> Option<String> {
    if let Some(raw) = extract_tag_inner(html, "title") {
        let cleaned = decode_html_entities(raw.trim());
        let cleaned = collapse_whitespace(&cleaned);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
    }
    if let Some(og) = extract_og_title(html) {
        let cleaned = decode_html_entities(og.trim());
        let cleaned = collapse_whitespace(&cleaned);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
    }
    None
}

/// Fetch the HTML page at `page_url` (e.g. `Referer`) with a short timeout and extract its `<title>`.
pub async fn fetch_page_title(
    client: &Client,
    page_url: &str,
    headers: &HashMap<String, String>,
) -> Option<String> {
    if !page_url.starts_with("http://") && !page_url.starts_with("https://") {
        return None;
    }
    let mut hdrs = HeaderMap::new();
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("cookie") || k.eq_ignore_ascii_case("user-agent") {
            if let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                hdrs.insert(name, val);
            }
        }
    }
    let resp = client
        .get(page_url)
        .headers(hdrs)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !ct.is_empty() && !ct.contains("html") && !ct.contains("xml") {
        return None;
    }
    let body = resp.text().await.ok()?;
    // Only scan the first 64 KiB where <head><title> lives.
    let head_slice = match body.char_indices().nth(65_536) {
        Some((idx, _)) => &body[..idx],
        None => &body,
    };
    let title = extract_html_title(head_slice);
    debug!(url = %page_url, title = ?title, "fetched HTML page title");
    title
}

/// Sanitize an arbitrary title/name into a safe Windows/POSIX `.mp4` filename.
pub fn title_to_mp4_filename(title: &str) -> Option<String> {
    let sanitized = sanitize_filename(title);
    if sanitized.is_empty() {
        return None;
    }
    let lower = sanitized.to_ascii_lowercase();
    let final_name = if has_explicit_media_container_ext(&lower) {
        sanitized
    } else if lower.ends_with(".m3u8") {
        format!("{}.mp4", &sanitized[..sanitized.len() - 5])
    } else if lower.ends_with(".mpd") || lower.ends_with(".m4s") {
        format!("{}.mp4", &sanitized[..sanitized.len() - 4])
    } else {
        format!("{sanitized}.mp4")
    };
    Some(final_name)
}

pub fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f' => '_',
            _ => c,
        })
        .collect();
    let collapsed = collapse_whitespace(&cleaned);
    let trimmed = collapsed.trim_matches(|c| c == '.' || c == ' ');
    // Cap length at 160 chars to avoid Windows MAX_PATH failures.
    trimmed.chars().take(160).collect()
}

fn extract_tag_inner<'a>(html: &'a str, tag: &str) -> Option<&'a str> {
    let lower = html.to_ascii_lowercase();
    let open_pat = format!("<{tag}");
    let start_tag = lower.find(&open_pat)?;
    let after_open = lower[start_tag + open_pat.len()..].find('>')?;
    let content_start = start_tag + open_pat.len() + after_open + 1;
    let close_pat = format!("</{tag}");
    let close_rel = lower[content_start..].find(&close_pat)?;
    Some(&html[content_start..content_start + close_rel])
}

fn extract_og_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let idx = lower.find("og:title")?;
    let tag_start = lower[..idx].rfind('<')?;
    let tag_end = lower[idx..].find('>')? + idx;
    let tag = &html[tag_start..=tag_end];
    let tag_lower = tag.to_ascii_lowercase();
    let c_idx = tag_lower.find("content=")?;
    let rest = &tag[c_idx + 8..];
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let inner = &rest[1..];
        let end = inner.find(quote)?;
        return Some(inner[..end].to_string());
    }
    None
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            if semi <= 10 {
                let ent = &after[..semi];
                if let Some(decoded) = decode_entity(ent) {
                    out.push_str(&decoded);
                    rest = &after[semi + 1..];
                    continue;
                }
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn decode_entity(ent: &str) -> Option<String> {
    match ent {
        "amp" => Some("&".into()),
        "lt" => Some("<".into()),
        "gt" => Some(">".into()),
        "quot" => Some("\"".into()),
        "apos" | "#39" => Some("'".into()),
        "nbsp" => Some(" ".into()),
        s if s.starts_with("#x") || s.starts_with("#X") => {
            u32::from_str_radix(&s[2..], 16)
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
        }
        s if s.starts_with('#') => s[1..]
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_sanitizes_html_title_to_mp4() {
        let html = "<html><head><title>  这里应该作为视频的名字.mp4  </title></head></html>";
        let t = extract_html_title(html).unwrap();
        assert_eq!(title_to_mp4_filename(&t).unwrap(), "这里应该作为视频的名字.mp4");

        let html2 = r#"<html><head><title>  Demo: Part 1 / 2 &amp; More  </title></head></html>"#;
        let t2 = extract_html_title(html2).unwrap();
        assert_eq!(title_to_mp4_filename(&t2).unwrap(), "Demo_ Part 1 _ 2 & More.mp4");

        let html3 = r#"<html><head><meta property="og:title" content="OG Video Title"></head></html>"#;
        assert_eq!(
            title_to_mp4_filename(&extract_html_title(html3).unwrap()).unwrap(),
            "OG Video Title.mp4"
        );
    }
}
