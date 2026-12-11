//! Static HTML & CSS resource extraction, domain boundary evaluation, and safe relative path mapping.

use adm_ipc::GrabberDomainScope;
use std::collections::HashSet;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedLink {
    pub url: Url,
    pub is_css: bool,
    pub is_page_link: bool,
    pub hint_kind: &'static str,
}

/// Normalize a URL for deduplication (strips `#fragment`).
pub fn normalize_crawl_url(url: &Url) -> String {
    let mut cloned = url.clone();
    cloned.set_fragment(None);
    cloned.to_string()
}

/// Evaluate whether `candidate` falls inside the configured `GrabberDomainScope`.
/// For page traversal (`is_page_traversal == true`), `AllowExternalResources` still restricts
/// recursive HTML crawling to the start host/subdomains so crawling stays bounded.
pub fn is_within_domain_scope(
    candidate: &Url,
    start: &Url,
    scope: GrabberDomainScope,
    is_page_traversal: bool,
) -> bool {
    if !matches!(candidate.scheme(), "http" | "https") {
        return false;
    }
    let Some(c_host) = candidate.host_str().map(|s| s.to_ascii_lowercase()) else {
        return false;
    };
    let Some(s_host) = start.host_str().map(|s| s.to_ascii_lowercase()) else {
        return false;
    };

    if c_host == s_host {
        return true;
    }
    let is_subdomain = c_host.len() > s_host.len()
        && c_host.ends_with(&s_host)
        && c_host.as_bytes()[c_host.len() - s_host.len() - 1] == b'.';

    match scope {
        GrabberDomainScope::SameHost => false,
        GrabberDomainScope::IncludeSubdomains => is_subdomain,
        GrabberDomainScope::AllowExternalResources => {
            if is_page_traversal {
                is_subdomain
            } else {
                true
            }
        }
    }
}

/// Extract static links and embedded assets from HTML (`<a>`, `<img>`, `<video>`, `<audio>`, `<source>`, `<script>`, `<link>`).
pub fn extract_html_links(html: &str, page_url: &Url) -> Vec<ExtractedLink> {
    let mut base = page_url.clone();
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(lt_rel) = html[i..].find('<') else {
            break;
        };
        let tag_start = i + lt_rel + 1;
        if tag_start >= bytes.len() {
            break;
        }
        // Skip HTML comments <!-- ... -->
        if html[tag_start..].starts_with("!--") {
            i = html[tag_start + 3..]
                .find("-->")
                .map(|p| tag_start + 3 + p + 3)
                .unwrap_or(bytes.len());
            continue;
        }
        let Some(gt_rel) = html[tag_start..].find('>') else {
            break;
        };
        let tag_raw = &html[tag_start..tag_start + gt_rel];
        i = tag_start + gt_rel + 1;

        let trimmed = tag_raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.starts_with('!') {
            continue;
        }
        let tag_name = trimmed
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();

        let attrs_str = &trimmed[tag_name.len()..];
        let attrs = parse_html_attrs(attrs_str);

        if tag_name == "base" {
            if let Some(href) = find_attr(&attrs, "href") {
                if let Ok(next_base) = page_url.join(&href) {
                    base = next_base;
                }
            }
            continue;
        }

        let (attr_name, hint_kind, is_page, is_css) = match tag_name.as_str() {
            "a" => ("href", "page", true, false),
            "img" => ("src", "image", false, false),
            "video" => ("src", "media", false, false),
            "audio" => ("src", "media", false, false),
            "source" => ("src", "media", false, false),
            "script" => ("src", "script", false, false),
            "link" => {
                let rel = find_attr(&attrs, "rel")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if rel.contains("stylesheet") {
                    ("href", "style", false, true)
                } else {
                    ("href", "other", false, false)
                }
            }
            _ => continue,
        };

        if let Some(raw_val) = find_attr(&attrs, attr_name) {
            push_resolved_link(&base, &raw_val, hint_kind, is_page, is_css, &mut seen, &mut out);
        }
        if tag_name == "video" {
            if let Some(poster) = find_attr(&attrs, "poster") {
                push_resolved_link(&base, &poster, "image", false, false, &mut seen, &mut out);
            }
        }
        if tag_name == "img" || tag_name == "source" {
            if let Some(srcset) = find_attr(&attrs, "srcset") {
                let ss_hint = if tag_name == "img" { "image" } else { "media" };
                for entry in split_srcset_entries(&srcset) {
                    if let Some(url_part) = entry.split_whitespace().next() {
                        push_resolved_link(&base, url_part, ss_hint, false, false, &mut seen, &mut out);
                    }
                }
            }
        }
    }

    // Also inspect inline `<style>` or `style="..."` `url(...)` references.
    for css_link in extract_css_links(html, &base) {
        let key = normalize_crawl_url(&css_link.url);
        if seen.insert(key) {
            out.push(css_link);
        }
    }

    out
}

/// Extract `url(...)` and `@import "..."` references from CSS text.
pub fn extract_css_links(css: &str, base_url: &Url) -> Vec<ExtractedLink> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let lower = css.to_ascii_lowercase();

    // Scan `url(...)`
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find("url(") {
        let start = pos + rel + 4;
        let Some(end_rel) = css[start..].find(')') else {
            break;
        };
        let raw = css[start..start + end_rel]
            .trim()
            .trim_matches(['"', '\'']);
        push_resolved_link(base_url, raw, "other", false, false, &mut seen, &mut out);
        pos = start + end_rel + 1;
    }

    // Scan `@import "..."` or `@import '...'`
    pos = 0;
    while let Some(rel) = lower[pos..].find("@import") {
        let after = (pos + rel + 7).min(css.len());
        let slice = css[after..].trim_start();
        if let Some(first) = slice.chars().next() {
            if first == '"' || first == '\'' {
                if let Some(end_q) = slice[1..].find(first) {
                    let raw = &slice[1..1 + end_q];
                    push_resolved_link(base_url, raw, "style", false, true, &mut seen, &mut out);
                }
            }
        }
        pos = after;
    }

    out
}

pub fn classify_resource_kind(url: &Url, mime: Option<&str>, hint: &str) -> String {
    if let Some(m) = mime {
        let ml = m.to_ascii_lowercase();
        if ml.starts_with("text/html") {
            return "page".into();
        }
        if ml.starts_with("text/css") {
            return "style".into();
        }
        if ml.starts_with("image/") {
            return "image".into();
        }
        if ml.starts_with("video/") || ml.starts_with("audio/") {
            return "media".into();
        }
        if ml.contains("javascript") {
            return "script".into();
        }
    }
    let ext = url_extension(url).unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" | "xhtml" | "php" | "asp" | "aspx" => "page".into(),
        "css" => "style".into(),
        "js" | "mjs" => "script".into(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "bmp" | "avif" => "image".into(),
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "mp3" | "wav" | "ogg" | "flac" | "m4a" => {
            "media".into()
        }
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "iso" => "archive".into(),
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "epub" | "csv" => {
            "document".into()
        }
        _ => hint.to_string(),
    }
}

pub fn url_extension(url: &Url) -> Option<String> {
    let seg = url.path_segments()?.next_back()?;
    let dot = seg.rfind('.')?;
    if dot == 0 || dot + 1 >= seg.len() {
        return None;
    }
    Some(seg[dot + 1..].to_ascii_lowercase())
}

/// Produce a traversal-safe site-relative path (`dir/subdir/file.ext`) and sanitized filename.
/// External hosts (under `AllowExternalResources` / `IncludeSubdomains`) are isolated under
/// `<sanitized-host>/...` so they cannot collide with same-host paths in mirror mode.
pub fn safe_relative_path_and_filename(
    url: &Url,
    start_url: &Url,
    is_html_page: bool,
) -> (String, String) {
    let mut parts: Vec<String> = Vec::new();
    let same_host = url
        .host_str()
        .zip(start_url.host_str())
        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
    if !same_host {
        if let Some(host) = url.host_str() {
            let clean_host = adm_core::probe::sanitize_filename(host);
            if !clean_host.is_empty() && clean_host != "." && clean_host != ".." {
                parts.push(clean_host);
            }
        }
    }
    let host_prefix_len = parts.len();
    if let Some(segs) = url.path_segments() {
        for seg in segs {
            if seg.is_empty() || seg == "." || seg == ".." {
                continue;
            }
            let clean = adm_core::probe::sanitize_filename(seg);
            if !clean.is_empty() && clean != "." && clean != ".." {
                parts.push(clean);
            }
        }
    }
    if parts.len() == host_prefix_len || url.path().ends_with('/') {
        let leaf = if is_html_page {
            "index.html".to_string()
        } else {
            "download.bin".to_string()
        };
        parts.push(leaf);
    }
    let filename = parts.last().cloned().unwrap_or_else(|| "download.bin".into());
    let rel = parts.join("/");
    (rel, filename)
}

fn push_resolved_link(
    base: &Url,
    raw: &str,
    hint_kind: &'static str,
    is_page: bool,
    is_css: bool,
    seen: &mut HashSet<String>,
    out: &mut Vec<ExtractedLink>,
) {
    let t = raw.trim();
    if t.is_empty()
        || t.starts_with('#')
        || t.starts_with("data:")
        || t.starts_with("javascript:")
        || t.starts_with("mailto:")
    {
        return;
    }
    let Ok(mut resolved) = base.join(t) else {
        return;
    };
    if !matches!(resolved.scheme(), "http" | "https") {
        return;
    }
    resolved.set_fragment(None);
    let key = resolved.to_string();
    if seen.insert(key) {
        let ext = url_extension(&resolved).unwrap_or_default();
        let css_flag = is_css || ext == "css";
        let page_flag = is_page && (ext.is_empty() || matches!(ext.as_str(), "html" | "htm" | "php" | "asp" | "aspx"));
        out.push(ExtractedLink {
            url: resolved,
            is_css: css_flag,
            is_page_link: page_flag,
            hint_kind,
        });
    }
}

fn parse_html_attrs(input: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let k_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'/' {
            i += 1;
        }
        if k_start == i {
            i += 1;
            continue;
        }
        let key = input[k_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                out.push((key, input[v_start..i].to_string()));
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                out.push((key, input[v_start..i].to_string()));
            }
        }
    }
    out
}

fn find_attr(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
}

/// Split an HTML `srcset` attribute into candidate entries without breaking `data:` URIs.
pub(super) fn split_srcset_entries(raw: &str) -> Vec<&str> {
    let mut entries = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        let is_data = raw[i..].len() >= 5 && raw[i..i + 5].eq_ignore_ascii_case("data:");
        if is_data {
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        }
        while i < bytes.len() && bytes[i] != b',' {
            i += 1;
        }
        entries.push(raw[start..i].trim());
        if i < bytes.len() && bytes[i] == b',' {
            i += 1;
        }
    }
    entries
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests;
