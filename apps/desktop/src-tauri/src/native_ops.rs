use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_LINK_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_EXPORT_FILE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct FileDragInfo {
    pub ready: bool,
    pub canonical_path: String,
    pub file_url: String,
    pub filename: String,
    pub mime: String,
}

fn guess_mime_from_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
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
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "txt" | "log" | "md" => "text/plain",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

fn path_to_file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(raw.len() + 16);
    if raw.starts_with('/') {
        encoded.push_str("file://");
    } else {
        encoded.push_str("file:///");
    }
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~' | b':') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn is_allowed_link_file_ext(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "url" | "webloc" | "txt" | "desktop" | "ef2" | "lst")
}

/// Launch the platform's native "Open With..." chooser for a downloaded file.
#[tauri::command]
pub async fn open_file_with_system(path: String) -> Result<(), String> {
    let trimmed = path.trim().to_string();
    if trimmed.is_empty() {
        return Err("file path is empty".into());
    }
    let target = PathBuf::from(&trimmed);
    if !target.exists() {
        return Err(format!("file does not exist: {}", target.display()));
    }

    tauri::async_runtime::spawn_blocking(move || open_with_platform(&target))
        .await
        .map_err(|e| format!("open_file_with_system task failed: {e}"))?
}

#[cfg(target_os = "windows")]
fn open_with_platform(path: &Path) -> Result<(), String> {
    Command::new("rundll32.exe")
        .arg("shell32.dll,OpenAs_RunDLL")
        .arg(path)
        .spawn()
        .map_err(|e| format!("failed to launch Windows Open With dialog: {e}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn open_with_platform(path: &Path) -> Result<(), String> {
    let script = r#"
on run argv
    set chosenApp to choose application with prompt "Choose an application to open this file:"
    return POSIX path of (path to chosenApp)
end run
"#;
    let output = Command::new("osascript")
        .arg("-e")
        .arg(script)
        .arg(path)
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let app_path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if app_path.is_empty() {
                return Ok(());
            }
            Command::new("open")
                .arg("-a")
                .arg(&app_path)
                .arg(path)
                .spawn()
                .map_err(|e| format!("failed to open file with '{app_path}': {e}"))?;
            Ok(())
        }
        Ok(out) => {
            // User pressed Cancel in AppleScript chooser (-128): treat as clean no-op.
            let stderr = String::from_utf8_lossy(&out.stderr);
            if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
                return Ok(());
            }
            Command::new("open")
                .arg("-R")
                .arg(path)
                .spawn()
                .map_err(|e| format!("fallback reveal in Finder failed: {e}"))?;
            Ok(())
        }
        Err(_) => {
            Command::new("open")
                .arg("-R")
                .arg(path)
                .spawn()
                .map_err(|e| format!("fallback reveal in Finder failed: {e}"))?;
            Ok(())
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_with_platform(path: &Path) -> Result<(), String> {
    if Command::new("xdg-open").arg(path).spawn().is_ok() {
        return Ok(());
    }
    Command::new("gio")
        .arg("open")
        .arg(path)
        .spawn()
        .map_err(|e| format!("failed to launch Linux file opener: {e}"))?;
    Ok(())
}

/// Read current plain text from the OS clipboard even when the webview is unfocused.
#[tauri::command]
pub async fn read_clipboard_text() -> Result<Option<String>, String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        tauri::async_runtime::spawn_blocking(|| {
            let mut clipboard = arboard::Clipboard::new()
                .map_err(|e| format!("clipboard unavailable: {e}"))?;
            match clipboard.get_text() {
                Ok(text) => Ok(Some(text)),
                Err(arboard::Error::ContentNotAvailable) => Ok(None),
                Err(e) => Err(format!("failed to read clipboard text: {e}")),
            }
        })
        .await
        .map_err(|e| format!("clipboard reader join error: {e}"))?
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        Ok(None)
    }
}

/// Safely read a dropped `.url`, `.webloc`, or `.txt` shortcut/link file from disk.
#[tauri::command]
pub async fn read_local_link_file(path: String) -> Result<String, String> {
    let target = PathBuf::from(path.trim());
    tauri::async_runtime::spawn_blocking(move || read_link_file_sync(&target))
        .await
        .map_err(|e| format!("read_local_link_file join error: {e}"))?
}

fn read_link_file_sync(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!("not a readable file: {}", path.display()));
    }
    if !is_allowed_link_file_ext(path) {
        return Err(format!(
            "unsupported link file type (expected .url, .webloc, or .txt): {}",
            path.display()
        ));
    }
    let meta = fs::metadata(path).map_err(|e| format!("cannot stat file: {e}"))?;
    if meta.len() > MAX_LINK_FILE_BYTES {
        return Err(format!(
            "link file exceeds {} KB safety limit",
            MAX_LINK_FILE_BYTES / 1024
        ));
    }
    let bytes = fs::read(path).map_err(|e| format!("failed to read link file: {e}"))?;

    // macOS Safari/Chrome `.webloc` files may be binary plists (`bplist00`); decode via `plutil` when available.
    #[cfg(target_os = "macos")]
    if bytes.starts_with(b"bplist00") {
        if let Ok(out) = Command::new("plutil")
            .args(["-convert", "xml1", "-o", "-"])
            .arg(path)
            .output()
        {
            if out.status.success() {
                return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
            }
        }
    }

    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Prepare and validate a finished local file for drag-out to external applications/folders.
#[tauri::command]
pub async fn start_file_drag(path: String) -> Result<FileDragInfo, String> {
    let target = PathBuf::from(path.trim());
    tauri::async_runtime::spawn_blocking(move || prepare_file_drag_sync(&target))
        .await
        .map_err(|e| format!("start_file_drag join error: {e}"))?
}

fn prepare_file_drag_sync(path: &Path) -> Result<FileDragInfo, String> {
    if !path.is_file() {
        return Err(format!("file not found for drag-out: {}", path.display()));
    }
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let filename = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download")
        .to_string();
    let mime = guess_mime_from_path(&canonical).to_string();
    let file_url = path_to_file_url(&canonical);

    Ok(FileDragInfo {
        ready: true,
        canonical_path: canonical.display().to_string(),
        file_url,
        filename,
        mime,
    })
}

/// Safely write an exported `.ef2` or `.txt` batch task file to disk.
#[tauri::command]
pub async fn write_export_file(path: String, content: String) -> Result<(), String> {
    let target = PathBuf::from(path.trim());
    tauri::async_runtime::spawn_blocking(move || write_export_file_sync(&target, &content))
        .await
        .map_err(|e| format!("write_export_file join error: {e}"))?
}

fn write_export_file_sync(path: &Path, content: &str) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("export destination path cannot be empty".into());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "ef2" | "txt") {
        return Err(format!(
            "unsupported export file extension (expected .ef2 or .txt): {}",
            path.display()
        ));
    }
    if content.len() > MAX_EXPORT_FILE_BYTES {
        return Err("export content exceeds 8 MB safety limit".into());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create export parent directory: {e}"))?;
        }
    }
    fs::write(path, content).map_err(|e| format!("failed to write export file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_url_and_webloc_and_rejects_disallowed_extensions() {
        let dir = std::env::temp_dir().join(format!(
            "adm-native-ops-test-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);

        let url_file = dir.join("sample.url");
        fs::write(&url_file, "[InternetShortcut]\nURL=https://example.com/app.zip\n").unwrap();
        let content = read_link_file_sync(&url_file).unwrap();
        assert!(content.contains("https://example.com/app.zip"));

        let exe_file = dir.join("not-a-link.bin");
        fs::write(&exe_file, b"binary").unwrap();
        assert!(read_link_file_sync(&exe_file).is_err());

        let drag = prepare_file_drag_sync(&url_file).unwrap();
        assert!(drag.ready);
        assert!(drag.file_url.starts_with("file://"));
        assert_eq!(drag.filename, "sample.url");

        let export_ok = dir.join("tasks.ef2");
        write_export_file_sync(&export_ok, "<\nhttps://example.com/a.zip\n>\n").unwrap();
        assert!(fs::read_to_string(&export_ok).unwrap().contains("a.zip"));

        let export_bad = dir.join("tasks.exe");
        assert!(write_export_file_sync(&export_bad, "nope").is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
