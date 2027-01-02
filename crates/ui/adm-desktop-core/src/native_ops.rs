use adm_ipc::batch_io::{extract_clipboard_entries, normalize_url_for_dedup};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use url::Url;

/// Maximum bytes read from dropped `.url` / `.webloc` / `.txt` shortcut files (256 KiB).
pub const MAX_LINK_FILE_BYTES: usize = 256 * 1024;

/// Payload used when dragging a completed local file out to external desktop apps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDragPayload {
    pub mime: String,
    pub filename: String,
    pub file_uri: String,
    pub download_url: String,
    pub plain_path: String,
}

/// Launch the platform's native "Open With..." application picker for a local file.
pub fn open_file_with_system(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("file path is empty".to_string());
    }
    if !path.exists() {
        return Err(format!("file does not exist: {}", path.display()));
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32.exe")
            .arg("shell32.dll,OpenAs_RunDLL")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("failed to invoke Windows Open With dialog: {e}"))
    }

    #[cfg(target_os = "macos")]
    {
        let owned = path.to_path_buf();
        std::thread::spawn(move || {
            let script = r#"POSIX path of (choose application with prompt "Choose an application to open this file:")"#;
            match std::process::Command::new("osascript")
                .arg("-e")
                .arg(script)
                .output()
            {
                Ok(out) if out.status.success() => {
                    let app_path = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !app_path.is_empty() {
                        let _ = std::process::Command::new("open")
                            .arg("-a")
                            .arg(app_path)
                            .arg(&owned)
                            .spawn();
                        return;
                    }
                    let _ = std::process::Command::new("open")
                        .arg("-R")
                        .arg(&owned)
                        .spawn();
                }
                Ok(out) => {
                    // User clicking Cancel yields AppleScript error -128; only fallback on real errors.
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    if !stderr.contains("-128") {
                        let _ = std::process::Command::new("open")
                            .arg("-R")
                            .arg(&owned)
                            .spawn();
                    }
                }
                Err(_) => {
                    let _ = std::process::Command::new("open")
                        .arg("-R")
                        .arg(&owned)
                        .spawn();
                }
            }
        });
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("failed to launch xdg-open: {e}"))
    }
}

/// Safely read a dropped `.url`, `.webloc` (XML or binary plist), `.desktop`, or `.txt` file
/// capped at 256 KiB and extract deduplicated `http(s)/ftp(s)` URLs.
pub fn extract_urls_from_link_file(path: &Path) -> Result<Vec<String>, String> {
    let file = File::open(path).map_err(|e| format!("failed to open {}: {e}", path.display()))?;
    let mut buf = Vec::new();
    file.take(MAX_LINK_FILE_BYTES as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "webloc" && buf.starts_with(b"bplist00") {
        return Ok(extract_urls_from_binary_bytes(&buf));
    }

    let content = String::from_utf8_lossy(&buf);
    if ext == "url" || ext == "desktop" {
        return Ok(parse_windows_url_file(&content));
    }
    if ext == "webloc" {
        return Ok(parse_xml_webloc(&content));
    }
    Ok(extract_urls_from_drop_text(&content))
}

/// Extract deduplicated `http(s)/ftp(s)` URLs from `text/uri-list`, HTML `<a href>` snippets,
/// or plain multi-URL drop text.
pub fn extract_urls_from_drop_text(text: &str) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    let html_urls = parse_html_anchor_urls(text);
    let has_html = !html_urls.is_empty();
    candidates.extend(parse_uri_list(text));
    candidates.extend(html_urls);
    if !has_html {
        candidates.extend(
            extract_clipboard_entries(text)
                .into_iter()
                .map(|entry| entry.url),
        );
    }
    dedupe_valid_urls(candidates)
}

/// Combine `text/uri-list`, `text/html`, and `text/plain` DataTransfer parts into deduplicated URLs.
pub fn extract_urls_from_drop_parts(
    uri_list: Option<&str>,
    html: Option<&str>,
    plain: Option<&str>,
) -> Vec<String> {
    let mut candidates = Vec::new();
    if let Some(u) = uri_list {
        candidates.extend(parse_uri_list(u));
    }
    if let Some(h) = html {
        candidates.extend(parse_html_anchor_urls(h));
    }
    if let Some(p) = plain {
        candidates.extend(
            extract_clipboard_entries(p)
                .into_iter()
                .map(|entry| entry.url),
        );
    }
    dedupe_valid_urls(candidates)
}

/// Build a normalized `file://` URI for cross-app drag-out on Unix and Windows paths.
pub fn build_local_file_uri(raw_path: &str) -> String {
    let normalized = raw_path.trim().replace('\\', "/");
    if normalized.is_empty() {
        return String::new();
    }
    let prefix = if normalized.starts_with('/') {
        "file://"
    } else {
        "file:///"
    };
    let encoded = normalized
        .split('/')
        .enumerate()
        .map(|(idx, seg)| {
            if idx == 0 && is_windows_drive(seg) {
                seg.to_string()
            } else {
                encode_uri_segment(seg)
            }
        })
        .collect::<Vec<_>>()
        .join("/");
    format!("{prefix}{encoded}")
}

/// Build HTML5 `DownloadURL` MIME payload and `file://` URI for dragging a completed file out.
pub fn file_drag_payload(path: &Path) -> FileDragPayload {
    let plain_path = path.display().to_string();
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("download")
        .to_string();
    let mime = guess_mime_from_filename(&filename).to_string();
    let file_uri = build_local_file_uri(&plain_path);
    let download_url = format!("{mime}:{filename}:{file_uri}");
    FileDragPayload {
        mime,
        filename,
        file_uri,
        download_url,
        plain_path,
    }
}

pub fn guess_mime_from_filename(filename: &str) -> &'static str {
    let ext = filename
        .rsplit('.')
        .next()
        .filter(|_| filename.contains('.'))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "zip" => "application/zip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "iso" | "dmg" => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

fn parse_uri_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if is_supported_download_url(trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn parse_html_anchor_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let lower_bytes = lower.as_bytes();
    let mut pos = 0usize;

    while pos < lower_bytes.len() {
        let next_href = lower[pos..].find("href").map(|o| (pos + o, 4usize));
        let next_src = lower[pos..].find("src").map(|o| (pos + o, 3usize));
        let Some((attr_start, attr_len)) = (match (next_href, next_src) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }) else {
            break;
        };

        // Ensure attribute boundary before `href` / `src`
        if attr_start > 0 {
            let prev = lower_bytes[attr_start - 1];
            if prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'-' {
                pos = attr_start + attr_len;
                continue;
            }
        }

        let mut i = attr_start + attr_len;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            pos = i;
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        let (val_start, val_end, next_pos) = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] != quote {
                end += 1;
            }
            (start, end, (end + 1).min(bytes.len()))
        } else {
            let start = i;
            let mut end = start;
            while end < bytes.len() && !bytes[end].is_ascii_whitespace() && bytes[end] != b'>' {
                end += 1;
            }
            (start, end, end)
        };

        if val_end > val_start {
            let decoded = decode_html_entities(&html[val_start..val_end]);
            let trimmed = decoded.trim();
            if is_supported_download_url(trimmed) {
                out.push(trimmed.to_string());
            }
        }
        pos = next_pos.max(attr_start + 1);
    }
    out
}

fn parse_windows_url_file(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some((key, val)) = trimmed.split_once('=') {
            if key.trim().eq_ignore_ascii_case("url") {
                let candidate = val.trim();
                if is_supported_download_url(candidate) {
                    out.push(candidate.to_string());
                }
            }
        }
    }
    if !out.is_empty() {
        return dedupe_valid_urls(out);
    }
    extract_urls_from_drop_text(content)
}

fn parse_xml_webloc(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = content.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(key_off) = lower[pos..].find("<key>") {
        let key_start = pos + key_off + 5;
        let Some(key_end_off) = lower[key_start..].find("</key>") else {
            break;
        };
        let key_end = key_start + key_end_off;
        let key_name = content[key_start..key_end].trim();
        let after_key = key_end + 6;
        if key_name.eq_ignore_ascii_case("url") {
            if let Some(str_off) = lower[after_key..].find("<string>") {
                let val_start = after_key + str_off + 8;
                if let Some(val_end_off) = lower[val_start..].find("</string>") {
                    let raw = content[val_start..val_start + val_end_off].trim();
                    let decoded = decode_html_entities(raw);
                    if is_supported_download_url(decoded.trim()) {
                        out.push(decoded.trim().to_string());
                    }
                    pos = val_start + val_end_off + 9;
                    continue;
                }
            }
        }
        pos = after_key;
    }
    if !out.is_empty() {
        return dedupe_valid_urls(out);
    }
    extract_urls_from_drop_text(content)
}

/// Extract ASCII HTTP(S)/FTP(S) URLs embedded in a macOS binary plist (`.webloc` `bplist00`).
fn extract_urls_from_binary_bytes(bytes: &[u8]) -> Vec<String> {
    let prefixes: &[&[u8]] = &[b"https://", b"http://", b"ftps://", b"ftp://"];
    let mut candidates = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let matched = prefixes
            .iter()
            .find(|p| bytes[i..].len() >= p.len() && bytes[i..i + p.len()].eq_ignore_ascii_case(p));
        if matched.is_some() {
            let start = i;
            let mut end = start;
            while end < bytes.len() {
                let b = bytes[end];
                if !(0x21..=0x7e).contains(&b) || matches!(b, b'"' | b'\'' | b'<' | b'>' | b'\\') {
                    break;
                }
                end += 1;
            }
            if let Ok(s) = std::str::from_utf8(&bytes[start..end]) {
                let trimmed = s.trim_end_matches([')', ']', '}', ',', '.', ';']);
                if is_supported_download_url(trimmed) {
                    candidates.push(trimmed.to_string());
                }
            }
            i = end.max(start + 1);
        } else {
            i += 1;
        }
    }
    dedupe_valid_urls(candidates)
}

fn decode_html_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&AMP;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn is_supported_download_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw.trim()) else {
        return false;
    };
    matches!(parsed.scheme(), "http" | "https" | "ftp" | "ftps") && parsed.host_str().is_some()
}

fn dedupe_valid_urls(candidates: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in candidates {
        let trimmed = item.trim();
        let Ok(parsed) = Url::parse(trimmed) else {
            continue;
        };
        if !matches!(parsed.scheme(), "http" | "https" | "ftp" | "ftps")
            || parsed.host_str().is_none()
        {
            continue;
        }
        let key = normalize_url_for_dedup(parsed.as_str());
        if seen.insert(key) {
            out.push(parsed.to_string());
        }
    }
    out
}

fn is_windows_drive(seg: &str) -> bool {
    let b = seg.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn encode_uri_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for b in seg.bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'.'
                    | b'_'
                    | b'~'
                    | b'('
                    | b')'
                    | b'!'
                    | b'$'
                    | b'\''
                    | b'*'
                    | b'+'
                    | b','
                    | b';'
                    | b'='
                    | b'@'
            );
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub use crate::clipboard_monitor::{read_clipboard_text, write_clipboard_text};
