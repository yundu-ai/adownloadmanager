use std::path::{Path, PathBuf};

pub fn sanitize_subtitle_stem(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "subtitle".to_string();
    }
    let cleaned: String = trimmed
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed_dots = cleaned.trim().trim_end_matches('.');
    if trimmed_dots.is_empty() {
        "subtitle".to_string()
    } else {
        trimmed_dots.to_string()
    }
}

pub fn sanitize_lang_code(lang: &str) -> String {
    let cleaned: String = lang
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    if cleaned.is_empty() {
        "und".to_string()
    } else {
        cleaned
    }
}

pub fn standalone_subtitle_filename(title: &str, lang: &str, ext: &str) -> String {
    let stem = sanitize_subtitle_stem(title);
    let code = sanitize_lang_code(lang);
    let ext = ext.trim().trim_start_matches('.');
    format!("{stem}.{code}.{ext}")
}

pub fn sidecar_subtitle_filename(video_path: &Path, lang: &str, ext: &str) -> PathBuf {
    let stem = video_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let code = sanitize_lang_code(lang);
    let ext = ext.trim().trim_start_matches('.');
    let file_name = format!("{stem}.{code}.{ext}");
    match video_path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(file_name),
        _ => PathBuf::from(file_name),
    }
}

pub fn bilingual_subtitle_filename(base_stem: &str, lang1: &str, lang2: &str, ext: &str) -> String {
    let stem = sanitize_subtitle_stem(base_stem);
    let c1 = sanitize_lang_code(lang1);
    let c2 = sanitize_lang_code(lang2);
    let ext = ext.trim().trim_start_matches('.');
    format!("{stem}.{c1}-{c2}.{ext}")
}
