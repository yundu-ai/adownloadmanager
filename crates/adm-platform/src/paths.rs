use std::path::PathBuf;

pub const WINDOWS_PIPE_NAME: &str = r"\\.\pipe\adm-ipc-v1";

/// Per-user application data directory across Windows, macOS, and Linux.
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("ADM");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("ADM");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(xdg).join("adm");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local").join("share").join("adm");
        }
    }
    std::env::temp_dir().join("ADM")
}

/// Default download directory across Windows, macOS, and Linux.
pub fn default_download_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(profile).join("Downloads").join("ADM");
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Downloads").join("ADM");
        }
    }
    PathBuf::from("downloads")
}

pub fn ipc_token_path() -> PathBuf {
    data_dir().join("ipc_token")
}

pub fn daemon_lock_path() -> PathBuf {
    data_dir().join("adm-daemon.lock")
}

pub fn gui_lock_path() -> PathBuf {
    data_dir().join("adm-gui.lock")
}

/// Directory where user-supplied external JSON language packs reside (`<data_dir>/locales/<lang>/<module>.json`).
pub fn locales_dir() -> PathBuf {
    data_dir().join("locales")
}

/// Platform-appropriate executable filename (appends `.exe` on Windows).
pub fn exe_name(stem: &str) -> String {
    if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem.to_string()
    }
}

/// Cross-platform local IPC socket endpoint:
/// - Windows: Named Pipe (`\\.\pipe\adm-ipc-v1`)
/// - macOS / Linux: Unix Domain Socket (`adm-ipc-v1.sock`)
pub fn local_socket_endpoint() -> String {
    #[cfg(windows)]
    {
        WINDOWS_PIPE_NAME.to_string()
    }
    #[cfg(unix)]
    {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(data_dir);
        base.join("adm-ipc-v1.sock").display().to_string()
    }
}
