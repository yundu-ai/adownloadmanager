use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

/// Placeholder used when redacting secrets in broadcast IPC payloads and debug logs (ADR-0005).
pub const REDACTED_SECRET: &str = "***";

/// Strategy when a downloaded file's target path already exists on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    AutoRename,
    Overwrite,
    Skip,
    Ask,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HostConnectionRule {
    pub pattern: String,
    pub max_connections: usize,
}

fn default_site_login_protocol() -> String {
    "all".to_string()
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SiteLogin {
    pub pattern: String,
    /// `"http"` | `"ftp"` | `"all"`
    #[serde(default = "default_site_login_protocol")]
    pub protocol: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub domain: Option<String>,
}

impl fmt::Debug for SiteLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SiteLogin")
            .field("pattern", &self.pattern)
            .field("protocol", &self.protocol)
            .field("username", &self.username)
            .field(
                "password",
                &if self.password.is_empty() {
                    ""
                } else {
                    "[REDACTED]"
                },
            )
            .field("domain", &self.domain)
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppSettings {
    /// UI language code (built-in `"zh-CN"`, `"en"`, or any external locale directory name).
    pub language: String,
    pub download_dir: String,
    pub default_max_connections: usize,
    #[serde(default)]
    pub speed_limiter_enabled: bool,
    pub global_speed_limit_kbps: u64,
    pub default_user_agent: String,
    pub capture_extensions: Vec<String>,
    pub excluded_domains: Vec<String>,
    /// Per-domain max concurrent connection overrides (exact or `*.example.com`).
    #[serde(default)]
    pub host_connection_rules: Vec<HostConnectionRule>,
    /// Site credentials matched by host pattern for HTTP Basic / Digest / NTLM authentication.
    #[serde(default)]
    pub site_logins: Vec<SiteLogin>,
    /// `"system"` | `"direct"` | `"manual"` | `"pac"`
    pub proxy_mode: String,
    /// `"http"` | `"https"` | `"socks5h"`
    pub proxy_scheme: String,
    pub proxy_host: String,
    pub proxy_port: String,
    pub proxy_username: String,
    pub proxy_password: String,
    /// PAC auto-proxy script location (local file path, `file://`, or `http(s)://` URL).
    #[serde(default)]
    pub proxy_pac_url: String,
    /// Domain patterns bypassing proxies (exact or wildcard, e.g. `*.internal.corp`, `localhost`).
    #[serde(default)]
    pub proxy_bypass_list: Vec<String>,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    /// When true, browser-captured Download Offers skip the confirmation dialog and start immediately.
    #[serde(default)]
    pub silent_download_mode: bool,
    /// When true, closing the main window hides it to the system tray instead of exiting the GUI.
    #[serde(default = "default_close_to_tray")]
    pub close_to_tray: bool,
    /// When true, automatically open an independent task progress window when a download starts.
    #[serde(default)]
    pub auto_open_progress_window: bool,
    /// When true, monitor the OS clipboard for matching download URLs and show Download Offer.
    #[serde(default)]
    pub clipboard_monitor_enabled: bool,
    /// When true, display a compact always-on-top desktop drop target window (default false).
    #[serde(default)]
    pub drop_target_enabled: bool,
    /// Send a native OS notification when a download completes.
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    /// Play a sound with completion notifications.
    #[serde(default = "default_true")]
    pub notification_sound: bool,
    /// Enable running a custom post-processing command after each task finishes.
    #[serde(default)]
    pub post_process_enabled: bool,
    /// Command template supporting `{file}`, `{dir}`, and `{category}` placeholders.
    #[serde(default)]
    pub post_process_command: String,
    /// Launch `adm-daemon` automatically when the user logs in.
    #[serde(default)]
    pub autostart_enabled: bool,
    /// Optional explicit path to `ffmpeg` executable (empty = auto-detect from PATH).
    #[serde(default)]
    pub ffmpeg_path: String,
    /// Optional unpacked Chromium extension ID for Native Messaging Host registration.
    #[serde(default)]
    pub chrome_extension_id: String,
    /// When true, media streams skip variant selection and automatically pick the highest quality.
    #[serde(default)]
    pub media_auto_best_quality: bool,
    /// Modifier hotkey combo held when clicking a link to force ADM capture (default `"Alt+Shift"`).
    #[serde(default = "default_force_capture_hotkey")]
    pub force_capture_hotkey: String,
}

fn default_close_to_tray() -> bool {
    true
}

fn default_true() -> bool {
    true
}

fn default_force_capture_hotkey() -> String {
    "Alt+Shift".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "zh-CN".to_string(),
            download_dir: default_download_dir().display().to_string(),
            default_max_connections: 8,
            speed_limiter_enabled: false,
            global_speed_limit_kbps: 0,
            default_user_agent: default_user_agent(),
            capture_extensions: default_capture_extensions(),
            excluded_domains: default_excluded_domains(),
            host_connection_rules: Vec::new(),
            site_logins: Vec::new(),
            proxy_mode: "system".to_string(),
            proxy_scheme: "http".to_string(),
            proxy_host: "127.0.0.1".to_string(),
            proxy_port: "7897".to_string(),
            proxy_username: String::new(),
            proxy_password: String::new(),
            proxy_pac_url: String::new(),
            proxy_bypass_list: Vec::new(),
            conflict_policy: ConflictPolicy::default(),
            silent_download_mode: false,
            close_to_tray: true,
            auto_open_progress_window: false,
            clipboard_monitor_enabled: false,
            drop_target_enabled: false,
            notifications_enabled: true,
            notification_sound: true,
            post_process_enabled: false,
            post_process_command: String::new(),
            autostart_enabled: false,
            ffmpeg_path: String::new(),
            chrome_extension_id: String::new(),
            media_auto_best_quality: false,
            force_capture_hotkey: default_force_capture_hotkey(),
        }
    }
}

impl fmt::Debug for AppSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppSettings")
            .field("language", &self.language)
            .field("download_dir", &self.download_dir)
            .field("default_max_connections", &self.default_max_connections)
            .field("speed_limiter_enabled", &self.speed_limiter_enabled)
            .field("global_speed_limit_kbps", &self.global_speed_limit_kbps)
            .field("default_user_agent", &self.default_user_agent)
            .field("capture_extensions", &self.capture_extensions)
            .field("excluded_domains", &self.excluded_domains)
            .field("host_connection_rules", &self.host_connection_rules)
            .field("site_logins", &self.site_logins)
            .field("proxy_mode", &self.proxy_mode)
            .field("proxy_scheme", &self.proxy_scheme)
            .field("proxy_host", &self.proxy_host)
            .field("proxy_port", &self.proxy_port)
            .field("proxy_username", &self.proxy_username)
            .field(
                "proxy_password",
                &if self.proxy_password.is_empty() {
                    ""
                } else {
                    "[REDACTED]"
                },
            )
            .field("proxy_pac_url", &self.proxy_pac_url)
            .field("proxy_bypass_list", &self.proxy_bypass_list)
            .field("conflict_policy", &self.conflict_policy)
            .field("silent_download_mode", &self.silent_download_mode)
            .field("close_to_tray", &self.close_to_tray)
            .field("auto_open_progress_window", &self.auto_open_progress_window)
            .field("clipboard_monitor_enabled", &self.clipboard_monitor_enabled)
            .field("drop_target_enabled", &self.drop_target_enabled)
            .field("notifications_enabled", &self.notifications_enabled)
            .field("notification_sound", &self.notification_sound)
            .field("post_process_enabled", &self.post_process_enabled)
            .field("post_process_command", &self.post_process_command)
            .field("autostart_enabled", &self.autostart_enabled)
            .field("ffmpeg_path", &self.ffmpeg_path)
            .field("chrome_extension_id", &self.chrome_extension_id)
            .field("media_auto_best_quality", &self.media_auto_best_quality)
            .field("force_capture_hotkey", &self.force_capture_hotkey)
            .finish()
    }
}

impl AppSettings {
    /// Return a copy with secret fields redacted for broadcast IPC events and diagnostics (ADR-0005).
    pub fn redacted(&self) -> Self {
        let mut copy = self.clone();
        if !copy.proxy_password.is_empty() {
            copy.proxy_password = REDACTED_SECRET.to_string();
        }
        for login in &mut copy.site_logins {
            if !login.password.is_empty() {
                login.password = REDACTED_SECRET.to_string();
            }
        }
        copy
    }

    /// Build a custom proxy URL when `proxy_mode == "manual"`.
    pub fn manual_proxy_url(&self) -> Option<String> {
        let host = self.proxy_host.trim();
        let port = self.proxy_port.trim();
        if host.is_empty() {
            return None;
        }
        let scheme = match self.proxy_scheme.trim().to_ascii_lowercase().as_str() {
            "https" => "https",
            "socks" | "socks5" | "socks5h" => "socks5h",
            _ => "http",
        };
        let auth = if !self.proxy_username.trim().is_empty() {
            format!(
                "{}:{}@",
                percent_encode_userinfo(self.proxy_username.trim()),
                percent_encode_userinfo(&self.proxy_password)
            )
        } else {
            String::new()
        };
        if port.is_empty() {
            Some(format!("{scheme}://{auth}{host}"))
        } else {
            Some(format!("{scheme}://{auth}{host}:{port}"))
        }
    }
}

fn percent_encode_userinfo(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~');
        if safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn default_download_dir() -> PathBuf {
    adm_platform::default_download_dir()
}

pub fn default_user_agent() -> String {
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".to_string()
}

pub fn default_capture_extensions() -> Vec<String> {
    [
        "3GP", "7Z", "AAC", "APK", "AVI", "BIN", "BZ2", "EXE", "FLV", "GZ", "GZIP", "IMG", "ISO",
        "M4A", "M4V", "MKV", "MOV", "MP3", "MP4", "MPEG", "MPG", "MSI", "OGG", "PDF", "PPT", "RAR",
        "RMVB", "TAR", "WAV", "WEBM", "WMA", "WMV", "XZ", "ZIP",
    ]
    .into_iter()
    .map(|s| s.to_ascii_lowercase())
    .collect()
}

pub fn default_excluded_domains() -> Vec<String> {
    [
        "*.update.microsoft.com",
        "download.windowsupdate.com",
        "*.download.windowsupdate.com",
        "siteseal.thawte.com",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_passwords_in_debug_and_broadcast_copy() {
        let mut settings = AppSettings::default();
        settings.proxy_password = "super-secret-proxy-pw".into();
        settings.site_logins.push(SiteLogin {
            pattern: "*.example.com".into(),
            protocol: "all".into(),
            username: "alice".into(),
            password: "super-secret-site-pw".into(),
            domain: None,
        });

        let dbg = format!("{settings:?}");
        assert!(!dbg.contains("super-secret-proxy-pw"));
        assert!(!dbg.contains("super-secret-site-pw"));
        assert!(dbg.contains("[REDACTED]"));

        let safe = settings.redacted();
        assert_eq!(safe.proxy_password, REDACTED_SECRET);
        assert_eq!(safe.site_logins[0].password, REDACTED_SECRET);
        assert_eq!(settings.proxy_password, "super-secret-proxy-pw");
    }
}
