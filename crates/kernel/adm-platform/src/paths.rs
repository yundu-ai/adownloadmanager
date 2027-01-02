use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

pub const WINDOWS_PIPE_NAME: &str = r"\\.\pipe\adm-ipc-v1";
pub const ENV_DATA_DIR: &str = "ADM_DATA_DIR";
pub const PORTABLE_FLAG_FILE: &str = "portable.flag";
pub const PORTABLE_DATA_SUBDIR: &str = "data";

static DATA_DIR_OVERRIDE: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Configure a process-wide data directory override (e.g. from `--data-dir`).
/// Passing `None` (or an empty path) clears the explicit override.
pub fn init_data_dir_override(dir: Option<PathBuf>) {
    let normalized = dir.filter(|p| !p.as_os_str().is_empty());
    *DATA_DIR_OVERRIDE.write().unwrap() = normalized;
}

/// Read the currently configured process-wide data directory override, if any.
pub fn data_dir_override() -> Option<PathBuf> {
    DATA_DIR_OVERRIDE.read().unwrap().clone()
}

/// Default per-user OS application data directory (non-portable fallback).
pub fn os_default_data_dir() -> PathBuf {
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

/// Pure resolver returning `(resolved_data_dir, is_portable)`.
///
/// Precedence:
/// 1. Explicit process override (`--data-dir` / `init_data_dir_override`)
/// 2. `ADM_DATA_DIR` environment variable
/// 3. `portable.flag` placed next to the executable -> `<exe_dir>/data`
/// 4. Standard OS user application data directory
pub fn resolve_data_dir_with(
    explicit_override: Option<&Path>,
    env_data_dir: Option<&OsStr>,
    exe_path: Option<&Path>,
) -> (PathBuf, bool) {
    if let Some(dir) = explicit_override.filter(|p| !p.as_os_str().is_empty()) {
        return (dir.to_path_buf(), true);
    }
    if let Some(env_val) = env_data_dir.filter(|v| !v.is_empty()) {
        return (PathBuf::from(env_val), true);
    }
    if let Some(exe_dir) = exe_path.and_then(Path::parent) {
        if exe_dir.join(PORTABLE_FLAG_FILE).exists() {
            return (exe_dir.join(PORTABLE_DATA_SUBDIR), true);
        }
    }
    (os_default_data_dir(), false)
}

fn resolve_current_data_dir() -> (PathBuf, bool) {
    let explicit = data_dir_override();
    let env_val = std::env::var_os(ENV_DATA_DIR);
    let exe_path = std::env::current_exe().ok();
    resolve_data_dir_with(
        explicit.as_deref(),
        env_val.as_deref(),
        exe_path.as_deref(),
    )
}

/// Returns true if ADM is currently operating in Portable Mode (explicit override, `ADM_DATA_DIR`, or `portable.flag`).
pub fn is_portable_mode() -> bool {
    resolve_current_data_dir().1
}

/// Effective application data directory across Windows, macOS, and Linux (respects Portable Mode).
pub fn data_dir() -> PathBuf {
    resolve_current_data_dir().0
}

/// Default download directory across Windows, macOS, and Linux.
/// In Portable Mode, defaults to `<data_dir>/downloads` so nothing is created in the host OS home dir.
pub fn default_download_dir() -> PathBuf {
    let (dir, portable) = resolve_current_data_dir();
    if portable {
        return dir.join("downloads");
    }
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

/// Marker written when the user explicitly exits ADM, preventing background re-autostart.
pub fn daemon_stopped_marker_path() -> PathBuf {
    data_dir().join("adm-daemon.stopped")
}

pub fn daemon_stopped_by_user() -> bool {
    daemon_stopped_marker_path().is_file()
}

pub fn mark_daemon_stopped_by_user() -> std::io::Result<()> {
    let path = daemon_stopped_marker_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, b"stopped\n")
}

pub fn clear_daemon_stopped_by_user() -> std::io::Result<()> {
    match std::fs::remove_file(daemon_stopped_marker_path()) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// Directory where user-supplied external JSON language packs reside (`<data_dir>/locales/<lang>/<module>.json`).
pub fn locales_dir() -> PathBuf {
    data_dir().join("locales")
}

/// Directory where user-installed plugin packages reside (`<data_dir>/plugins/<plugin-id>/`).
pub fn plugins_dir() -> PathBuf {
    data_dir().join("plugins")
}

/// Private writable data directory allocated to an individual plugin (`<data_dir>/plugin_data/<plugin-id>/`).
pub fn plugin_data_dir(plugin_id: &str) -> PathBuf {
    data_dir().join("plugin_data").join(plugin_id)
}

/// Platform-appropriate executable filename (appends `.exe` on Windows).
pub fn exe_name(stem: &str) -> String {
    if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daemon_stop_marker_roundtrips_in_active_data_dir() {
        let dir = std::env::temp_dir().join(format!("adm-stop-marker-test-{}", std::process::id()));
        init_data_dir_override(Some(dir.clone()));
        assert!(!daemon_stopped_by_user());
        mark_daemon_stopped_by_user().unwrap();
        assert!(daemon_stopped_by_user());
        clear_daemon_stopped_by_user().unwrap();
        assert!(!daemon_stopped_by_user());
        init_data_dir_override(None);
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn fnv1a_64_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in input.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Cross-platform local IPC socket endpoint:
/// - Windows: Named Pipe (`\\.\pipe\adm-ipc-v1`, or scoped per portable `data_dir`)
/// - macOS / Linux: Unix Domain Socket (`adm-ipc-v1.sock`, always under `data_dir()` in Portable Mode,
///   falling back to a deterministic hashed `/tmp/adm-ipc-<hash>.sock` only when the path would
///   exceed the 104-byte Unix `sockaddr_un.sun_path` kernel limit).
pub fn local_socket_endpoint() -> String {
    let (dir, portable) = resolve_current_data_dir();
    #[cfg(windows)]
    {
        if portable {
            let hash = fnv1a_64_hex(&dir.to_string_lossy().to_ascii_lowercase());
            format!("{WINDOWS_PIPE_NAME}-{hash}")
        } else {
            WINDOWS_PIPE_NAME.to_string()
        }
    }
    #[cfg(unix)]
    {
        let base = if portable {
            dir.clone()
        } else {
            std::env::var_os("XDG_RUNTIME_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| dir.clone())
        };
        let candidate = base.join("adm-ipc-v1.sock").display().to_string();
        if candidate.len() <= 96 {
            candidate
        } else {
            let hash = fnv1a_64_hex(&dir.to_string_lossy());
            format!("/tmp/adm-ipc-{hash}.sock")
        }
    }
}
