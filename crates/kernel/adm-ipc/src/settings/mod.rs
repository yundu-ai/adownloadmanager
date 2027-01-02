pub mod types;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

use crate::protocol::subtitle::SubtitlePreferences;
use crate::protocol::tools::ExternalToolsSettings;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

pub use types::{
    default_media_panel_extensions, percent_encode_userinfo, ConflictPolicy, DownloadQuotaConfig,
    DuplicateUrlPolicy, HostConnectionRule, ManualProxySpec, MediaPanelSettings,
    PerProtocolProxies, SiteLogin, SoundEventConfig, SoundEventsSettings, UiPreferences,
    REDACTED_SECRET,
};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppSettings {
    /// UI language code (built-in `"zh-CN"`, `"en"`, or any external locale directory name).
    pub language: String,
    pub download_dir: String,
    /// Recently selected download directories, newest first.
    #[serde(default)]
    pub download_dir_history: Vec<String>,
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
    /// Site credentials matched by host pattern + path prefix for HTTP/FTP authentication.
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
    /// Optional independent proxy settings per protocol (HTTP, HTTPS, FTP, SOCKS5).
    #[serde(default)]
    pub per_protocol_proxies: PerProtocolProxies,
    /// FTP data transfer mode: `"auto"` (passive with active fallback) | `"passive"` | `"active"`.
    #[serde(default = "default_ftp_data_mode")]
    pub ftp_data_mode: String,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    #[serde(default)]
    pub duplicate_url_policy: DuplicateUrlPolicy,
    /// Optional dedicated temporary directory for `.admpart` / checkpoint / Media Fragments.
    #[serde(default)]
    pub temp_download_dir: String,
    /// When true, allow resuming even if server `Last-Modified` changed while size matches.
    #[serde(default)]
    pub ignore_server_mtime_on_resume: bool,
    /// When true, set finalized local file modification time from server `Last-Modified`.
    #[serde(default)]
    pub set_file_mtime_from_server: bool,
    /// When true, updating save directory in Download Offer updates that Category's default dir.
    #[serde(default)]
    pub remember_last_category_dir: bool,
    /// When true, start a bounded background prefetch while a Download Offer awaits confirmation.
    #[serde(default)]
    pub offer_prefetch_enabled: bool,
    /// Maximum buffer size (MiB) for background Download Offer prefetch (default 32).
    #[serde(default = "default_offer_prefetch_max_mb")]
    pub offer_prefetch_max_mb: u64,
    /// When true, browser-captured Download Offers skip the confirmation dialog and start immediately.
    #[serde(default)]
    pub silent_download_mode: bool,
    /// When true, closing the main window hides it to the system tray instead of exiting the GUI.
    #[serde(default = "default_close_to_tray")]
    pub close_to_tray: bool,
    /// When true, automatically open an independent task progress window when a download starts.
    #[serde(default = "default_true")]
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
    /// Per-event sound notification configuration.
    #[serde(default)]
    pub sound_events: SoundEventsSettings,
    /// Enable running a custom post-processing command after each task finishes.
    #[serde(default)]
    pub post_process_enabled: bool,
    /// Command template supporting `{file}`, `{dir}`, `{category}`, and `[File]` placeholders.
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
    /// Modifier hotkey combo held when clicking a link to bypass ADM capture (default `"Alt"`).
    #[serde(default = "default_bypass_capture_hotkey")]
    pub bypass_capture_hotkey: String,
    /// Global sliding-window Download Quota configuration.
    #[serde(default)]
    pub download_quota: DownloadQuotaConfig,
    /// Browser floating media panel & selection bubble customization.
    #[serde(default)]
    pub media_panel: MediaPanelSettings,
    /// Safety cap for Live Recording duration in hours (default 6).
    #[serde(default = "default_live_recording_max_hours")]
    pub live_recording_max_hours: u64,
    /// Safety cap for Live Recording size in GiB (default 20).
    #[serde(default = "default_live_recording_max_gb")]
    pub live_recording_max_gb: u64,
    /// Desktop UI theme, preset, density, typography, and reduced-motion preferences.
    #[serde(default)]
    pub ui_preferences: UiPreferences,
    /// Enable periodic Quick Update checks against GitHub Releases.
    #[serde(default = "default_true")]
    pub quick_update_enabled: bool,
    /// Interval in days between automatic Quick Update checks (default 7).
    #[serde(default = "default_quick_update_interval_days")]
    pub quick_update_interval_days: u32,
    /// Multi-platform subtitle normalization, auto-translation, and CLI fallback preferences.
    #[serde(default)]
    pub subtitle_preferences: SubtitlePreferences,
    /// Custom paths and managed directory configuration for external CLI tools.
    #[serde(default)]
    pub external_tools: ExternalToolsSettings,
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

fn default_bypass_capture_hotkey() -> String {
    "Alt".to_string()
}

fn default_offer_prefetch_max_mb() -> u64 {
    32
}

fn default_live_recording_max_hours() -> u64 {
    6
}

fn default_live_recording_max_gb() -> u64 {
    20
}

fn default_ftp_data_mode() -> String {
    "auto".to_string()
}

fn default_quick_update_interval_days() -> u32 {
    7
}

/// Maximum number of download directories retained for selection.
pub const DOWNLOAD_DIR_HISTORY_LIMIT: usize = 12;

fn normalized_download_dir(dir: &str) -> String {
    let trimmed = dir.trim();
    let cleaned = trimmed.trim_end_matches(['\\', '/']);
    let is_root = cleaned.is_empty() || (cleaned.len() == 2 && cleaned.ends_with(':'));
    let value = if is_root { trimmed } else { cleaned };
    #[cfg(windows)]
    {
        value.replace('/', "\\")
    }
    #[cfg(not(windows))]
    {
        value.to_string()
    }
}

fn download_dir_key(dir: &str) -> String {
    let normalized = normalized_download_dir(dir);
    #[cfg(windows)]
    {
        normalized.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        normalized
    }
}

/// Records `dir` as the most recently used download directory, deduplicating and bounding history.
pub fn remember_download_dir(history: &mut Vec<String>, dir: &str) {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return;
    }
    let normalized = normalized_download_dir(trimmed);
    let key = download_dir_key(&normalized);
    history.retain(|item| download_dir_key(item) != key);
    history.insert(0, normalized);
    history.truncate(DOWNLOAD_DIR_HISTORY_LIMIT);
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "zh-CN".to_string(),
            download_dir: default_download_dir().display().to_string(),
            download_dir_history: Vec::new(),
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
            per_protocol_proxies: PerProtocolProxies::default(),
            ftp_data_mode: default_ftp_data_mode(),
            conflict_policy: ConflictPolicy::default(),
            duplicate_url_policy: DuplicateUrlPolicy::default(),
            temp_download_dir: String::new(),
            ignore_server_mtime_on_resume: false,
            set_file_mtime_from_server: false,
            remember_last_category_dir: false,
            offer_prefetch_enabled: false,
            offer_prefetch_max_mb: default_offer_prefetch_max_mb(),
            silent_download_mode: false,
            close_to_tray: true,
            auto_open_progress_window: true,
            clipboard_monitor_enabled: false,
            drop_target_enabled: false,
            notifications_enabled: true,
            notification_sound: true,
            sound_events: SoundEventsSettings::default(),
            post_process_enabled: false,
            post_process_command: String::new(),
            autostart_enabled: false,
            ffmpeg_path: String::new(),
            chrome_extension_id: String::new(),
            media_auto_best_quality: false,
            force_capture_hotkey: default_force_capture_hotkey(),
            bypass_capture_hotkey: default_bypass_capture_hotkey(),
            download_quota: DownloadQuotaConfig::default(),
            media_panel: MediaPanelSettings::default(),
            live_recording_max_hours: default_live_recording_max_hours(),
            live_recording_max_gb: default_live_recording_max_gb(),
            ui_preferences: UiPreferences::default(),
            quick_update_enabled: true,
            quick_update_interval_days: default_quick_update_interval_days(),
            subtitle_preferences: SubtitlePreferences::default(),
            external_tools: ExternalToolsSettings::default(),
        }
    }
}

impl fmt::Debug for AppSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppSettings")
            .field("language", &self.language)
            .field("download_dir", &self.download_dir)
            .field("download_dir_history", &self.download_dir_history)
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
            .field("per_protocol_proxies", &self.per_protocol_proxies)
            .field("ftp_data_mode", &self.ftp_data_mode)
            .field("conflict_policy", &self.conflict_policy)
            .field("duplicate_url_policy", &self.duplicate_url_policy)
            .field("temp_download_dir", &self.temp_download_dir)
            .field(
                "ignore_server_mtime_on_resume",
                &self.ignore_server_mtime_on_resume,
            )
            .field(
                "set_file_mtime_from_server",
                &self.set_file_mtime_from_server,
            )
            .field(
                "remember_last_category_dir",
                &self.remember_last_category_dir,
            )
            .field("offer_prefetch_enabled", &self.offer_prefetch_enabled)
            .field("offer_prefetch_max_mb", &self.offer_prefetch_max_mb)
            .field("silent_download_mode", &self.silent_download_mode)
            .field("close_to_tray", &self.close_to_tray)
            .field("auto_open_progress_window", &self.auto_open_progress_window)
            .field("clipboard_monitor_enabled", &self.clipboard_monitor_enabled)
            .field("drop_target_enabled", &self.drop_target_enabled)
            .field("notifications_enabled", &self.notifications_enabled)
            .field("notification_sound", &self.notification_sound)
            .field("sound_events", &self.sound_events)
            .field("post_process_enabled", &self.post_process_enabled)
            .field("post_process_command", &self.post_process_command)
            .field("autostart_enabled", &self.autostart_enabled)
            .field("ffmpeg_path", &self.ffmpeg_path)
            .field("chrome_extension_id", &self.chrome_extension_id)
            .field("media_auto_best_quality", &self.media_auto_best_quality)
            .field("force_capture_hotkey", &self.force_capture_hotkey)
            .field("bypass_capture_hotkey", &self.bypass_capture_hotkey)
            .field("download_quota", &self.download_quota)
            .field("media_panel", &self.media_panel)
            .field("live_recording_max_hours", &self.live_recording_max_hours)
            .field("live_recording_max_gb", &self.live_recording_max_gb)
            .field("ui_preferences", &self.ui_preferences)
            .field("quick_update_enabled", &self.quick_update_enabled)
            .field(
                "quick_update_interval_days",
                &self.quick_update_interval_days,
            )
            .field("subtitle_preferences", &self.subtitle_preferences)
            .field("external_tools", &self.external_tools)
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
        copy.per_protocol_proxies = copy.per_protocol_proxies.redacted();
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
