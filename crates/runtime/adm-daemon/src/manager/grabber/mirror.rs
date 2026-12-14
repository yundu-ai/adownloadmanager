//! Offline site mirroring: deterministic HTML & CSS link rewriting.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use url::Url;

use super::parser::{normalize_crawl_url, split_srcset_entries};

/// Compute a clean POSIX-style relative path from `from_file`'s parent directory to `to_file`.
pub fn relative_path_between(from_file: &Path, to_file: &Path) -> String {
    let from_dir = from_file.parent().unwrap_or_else(|| Path::new(""));
    let from_parts: Vec<Component<'_>> = from_dir
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect();
    let to_parts: Vec<Component<'_>> = to_file
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect();

    let mut common = 0usize;
    while common < from_parts.len()
        && common < to_parts.len()
        && from_parts[common] == to_parts[common]
    {
        common += 1;
    }

    let mut out: Vec<String> = Vec::new();
    for _ in common..from_parts.len() {
        out.push("..".to_string());
    }
    for comp in &to_parts[common..] {
        if let Component::Normal(os) = comp {
            out.push(os.to_string_lossy().into_owned());
        }
    }
    if out.is_empty() {
        to_file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        out.join("/")
    }
}

fn rewrite_reference(
    raw: &str,
    base_url: &Url,
    current_local_path: &Path,
    downloaded_map: &HashMap<String, PathBuf>,
) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("data:")
        || lower.starts_with("javascript:")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("blob:")
        || lower.starts_with("about:")
    {
        return None;
    }
    let Ok(resolved) = base_url.join(trimmed) else {
        return None;
    };
    if !matches!(resolved.scheme(), "http" | "https") {
        return None;
    }
    let fragment = resolved.fragment().map(str::to_string);
    let key = normalize_crawl_url(&resolved);

    if let Some(target_path) = downloaded_map.get(&key) {
        let mut rel = relative_path_between(current_local_path, target_path);
        if let Some(frag) = fragment {
            rel.push('#');
            rel.push_str(&frag);
        }
        Some(rel)
    } else {
        Some(resolved.to_string())
    }
}

/// Rewrite `url(...)` and `@import "..."` references in CSS text.
pub fn rewrite_css_links(
    css: &str,
    css_url: &Url,
    current_local_path: &Path,
    downloaded_map: &HashMap<String, PathBuf>,
) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len() + 64);
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i..].starts_with(b"/*") {
            let end = css[i + 2..]
                .find("*/")
                .map(|p| i + 2 + p + 2)
                .unwrap_or(bytes.len());
            out.push_str(&css[i..end]);
            i = end;
            continue;
        }

        let prev_is_ident = i > 0
            && (bytes[i - 1].is_ascii_alphanumeric()
                || bytes[i - 1] == b'-'
                || bytes[i - 1] == b'_');
        if !prev_is_ident
            && i + 4 <= bytes.len()
            && bytes[i..i + 4].eq_ignore_ascii_case(b"url(")
        {
            out.push_str(&css[i..i + 4]);
            let inner_start = i + 4;
            if let Some(close_pos) = find_css_url_close(css, inner_start) {
                let inner = &css[inner_start..close_pos];
                let (quote_ch, raw_url) = unwrap_quotes(inner.trim());
                if let Some(rewritten) =
                    rewrite_reference(raw_url, css_url, current_local_path, downloaded_map)
                {
                    if let Some(q) = quote_ch {
                        out.push(q);
                        out.push_str(&rewritten);
                        out.push(q);
                    } else {
                        out.push_str(&rewritten);
                    }
                } else {
                    out.push_str(inner);
                }
                out.push(')');
                i = close_pos + 1;
                continue;
            }
            i += 4;
            continue;
        }

        if i + 7 <= bytes.len() && bytes[i..i + 7].eq_ignore_ascii_case(b"@import") {
            let after_kw = i + 7;
            let ws_end = skip_ascii_ws(bytes, after_kw);
            if ws_end < bytes.len() && (bytes[ws_end] == b'"' || bytes[ws_end] == b'\'') {
                let q = bytes[ws_end];
                if let Some(rel_end) = css[ws_end + 1..].find(q as char) {
                    let end_q = ws_end + 1 + rel_end;
                    let raw_url = &css[ws_end + 1..end_q];
                    out.push_str(&css[i..ws_end + 1]);
                    match rewrite_reference(raw_url, css_url, current_local_path, downloaded_map) {
                        Some(rewritten) => out.push_str(&rewritten),
                        None => out.push_str(raw_url),
                    }
                    out.push(q as char);
                    i = end_q + 1;
                    continue;
                }
            }
            out.push_str(&css[i..after_kw]);
            i = after_kw;
            continue;
        }

        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn find_css_url_close(css: &str, start: usize) -> Option<usize> {
    let bytes = css.as_bytes();
    let mut i = start;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b')' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn unwrap_quotes(s: &str) -> (Option<char>, &str) {
    if s.len() >= 2 {
        let b = s.as_bytes();
        if (b[0] == b'"' && b[s.len() - 1] == b'"') || (b[0] == b'\'' && b[s.len() - 1] == b'\'') {
            return (Some(b[0] as char), &s[1..s.len() - 1]);
        }
    }
    (None, s)
}

fn skip_ascii_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// Rewrite `href`, `src`, `poster`, `srcset`, inline `style`, and `<style>` blocks in HTML.
pub fn rewrite_html_links(
    html: &str,
    page_url: &Url,
    current_local_path: &Path,
    downloaded_map: &HashMap<String, PathBuf>,
) -> String {
    let mut base_url = page_url.clone();
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len() + 128);
    let mut i = 0usize;

    while i < bytes.len() {
        let Some(lt_rel) = html[i..].find('<') else {
            out.push_str(&html[i..]);
            break;
        };
        out.push_str(&html[i..i + lt_rel]);
        let lt = i + lt_rel;

        if html[lt..].starts_with("<!--") {
            let end = html[lt + 4..]
                .find("-->")
                .map(|p| lt + 4 + p + 3)
                .unwrap_or(bytes.len());
            out.push_str(&html[lt..end]);
            i = end;
            continue;
        }

        let Some(gt) = find_html_tag_end(html, lt + 1) else {
            out.push_str(&html[lt..]);
            break;
        };

        let tag_inner = &html[lt + 1..gt];
        let trimmed = tag_inner.trim_start();
        if trimmed.is_empty()
            || trimmed.starts_with('/')
            || trimmed.starts_with('!')
            || trimmed.starts_with('?')
        {
            out.push_str(&html[lt..=gt]);
            i = gt + 1;
            continue;
        }

        let tag_name: String = trimmed
            .chars()
            .take_while(|c| !c.is_ascii_whitespace() && *c != '/')
            .collect::<String>()
            .to_ascii_lowercase();

        let (rewritten_tag, maybe_base) = rewrite_html_tag(
            tag_inner,
            &tag_name,
            &base_url,
            page_url,
            current_local_path,
            downloaded_map,
        );
        if let Some(next_base) = maybe_base {
            base_url = next_base;
        }
        out.push('<');
        out.push_str(&rewritten_tag);
        out.push('>');
        i = gt + 1;

        if tag_name == "style" && !tag_inner.trim_end().ends_with('/') {
            let end_css = find_closing_tag_ci(html, i, "</style").unwrap_or(bytes.len());
            out.push_str(&rewrite_css_links(
                &html[i..end_css],
                &base_url,
                current_local_path,
                downloaded_map,
            ));
            i = end_css;
        } else if tag_name == "script" && !tag_inner.trim_end().ends_with('/') {
            let end_js = find_closing_tag_ci(html, i, "</script").unwrap_or(bytes.len());
            out.push_str(&html[i..end_js]);
            i = end_js;
        }
    }
    out
}

fn find_html_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut i = start;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_closing_tag_ci(html: &str, from: usize, needle_lower: &str) -> Option<usize> {
    let bytes = html[from..].as_bytes();
    let target = needle_lower.as_bytes();
    if bytes.len() < target.len() {
        return None;
    }
    for idx in 0..=(bytes.len() - target.len()) {
        if bytes[idx..idx + target.len()].eq_ignore_ascii_case(target) {
            return Some(from + idx);
        }
    }
    None
}

fn rewrite_html_tag(
    tag_inner: &str,
    tag_name: &str,
    base_url: &Url,
    page_url: &Url,
    current_local_path: &Path,
    downloaded_map: &HashMap<String, PathBuf>,
) -> (String, Option<Url>) {
    let bytes = tag_inner.as_bytes();
    let mut out = String::with_capacity(tag_inner.len() + 32);
    let mut next_base: Option<Url> = None;

    let mut i = skip_ascii_ws(bytes, 0);
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' {
        i += 1;
    }
    out.push_str(&tag_inner[..i]);

    while i < bytes.len() {
        let ws_start = i;
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        out.push_str(&tag_inner[ws_start..i]);
        if i >= bytes.len() {
            break;
        }

        let k_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let key_raw = &tag_inner[k_start..i];
        let key_lower = key_raw.to_ascii_lowercase();
        out.push_str(key_raw);

        let eq_ws = skip_ascii_ws(bytes, i);
        if eq_ws >= bytes.len() || bytes[eq_ws] != b'=' {
            continue;
        }
        let val_start = skip_ascii_ws(bytes, eq_ws + 1);
        out.push_str(&tag_inner[i..val_start]);
        i = val_start;
        if i >= bytes.len() {
            break;
        }

        let (quote, val_raw, next_i) = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            let v_start = i + 1;
            let v_end = tag_inner[v_start..]
                .find(q as char)
                .map(|p| v_start + p)
                .unwrap_or(bytes.len());
            (Some(q as char), &tag_inner[v_start..v_end], (v_end + 1).min(bytes.len()))
        } else {
            let v_start = i;
            let mut v_end = i;
            while v_end < bytes.len() && !bytes[v_end].is_ascii_whitespace() {
                v_end += 1;
            }
            (None, &tag_inner[v_start..v_end], v_end)
        };
        i = next_i;

        if tag_name == "base" && key_lower == "href" {
            if let Ok(resolved_base) = page_url.join(val_raw.trim()) {
                next_base = Some(resolved_base);
            }
            emit_attr_value(&mut out, quote, val_raw);
            continue;
        }

        let rewritten = match key_lower.as_str() {
            "href" | "src" | "poster" => {
                rewrite_reference(val_raw, base_url, current_local_path, downloaded_map)
            }
            "srcset" => Some(rewrite_srcset(
                val_raw,
                base_url,
                current_local_path,
                downloaded_map,
            )),
            "style" => Some(rewrite_css_links(
                val_raw,
                base_url,
                current_local_path,
                downloaded_map,
            )),
            _ => None,
        };
        emit_attr_value(&mut out, quote, rewritten.as_deref().unwrap_or(val_raw));
    }

    (out, next_base)
}

fn emit_attr_value(out: &mut String, quote: Option<char>, val: &str) {
    if let Some(q) = quote {
        out.push(q);
        out.push_str(val);
        out.push(q);
    } else if val.contains(|c: char| c.is_ascii_whitespace()) {
        out.push('"');
        out.push_str(val);
        out.push('"');
    } else {
        out.push_str(val);
    }
}

fn rewrite_srcset(
    raw: &str,
    base_url: &Url,
    current_local_path: &Path,
    downloaded_map: &HashMap<String, PathBuf>,
) -> String {
    let mut parts = Vec::new();
    for entry in split_srcset_entries(raw) {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut split = trimmed.splitn(2, char::is_whitespace);
        let url_part = split.next().unwrap_or("");
        let desc_part = split.next().map(str::trim).filter(|s| !s.is_empty());
        let final_url =
            rewrite_reference(url_part, base_url, current_local_path, downloaded_map)
                .unwrap_or_else(|| url_part.to_string());
        if let Some(desc) = desc_part {
            parts.push(format!("{final_url} {desc}"));
        } else {
            parts.push(final_url);
        }
    }
    parts.join(", ")
}

#[cfg(test)]
#[path = "mirror_tests.rs"]
mod tests;
