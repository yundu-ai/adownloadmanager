use serde::{Deserialize, Serialize};
use std::fmt;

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

/// Strategy when adding a Download Task whose URL matches an existing task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateUrlPolicy {
    #[default]
    Ask,
    Overwrite,
    AutoRename,
    OpenExisting,
    Skip,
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
    /// Optional URL path prefix for directory-scoped Site Login matching (e.g. `"/private/docs"`).
    #[serde(default)]
    pub path_prefix: String,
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
            .field("path_prefix", &self.path_prefix)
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

/// Manual proxy server specification for a single protocol (HTTP, HTTPS, FTP, or SOCKS5).
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ManualProxySpec {
    pub scheme: String,
    pub host: String,
    pub port: String,
    pub username: String,
    pub password: String,
}

impl fmt::Debug for ManualProxySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManualProxySpec")
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field(
                "password",
                &if self.password.is_empty() {
                    ""
                } else {
                    "[REDACTED]"
                },
            )
            .finish()
    }
}

impl ManualProxySpec {
    pub fn redacted(&self) -> Self {
        let mut copy = self.clone();
        if !copy.password.is_empty() {
            copy.password = REDACTED_SECRET.to_string();
        }
        copy
    }

    pub fn to_proxy_url(&self, default_scheme: &str) -> Option<String> {
        let host = self.host.trim();
        let port = self.port.trim();
        if host.is_empty() {
            return None;
        }
        let raw_scheme = if self.scheme.trim().is_empty() {
            default_scheme
        } else {
            self.scheme.trim()
        };
        let scheme = match raw_scheme.to_ascii_lowercase().as_str() {
            "https" => "https",
            "socks" | "socks5" | "socks5h" => "socks5h",
            "ftp" => "ftp",
            _ => "http",
        };
        let auth = if !self.username.trim().is_empty() {
            format!(
                "{}:{}@",
                percent_encode_userinfo(self.username.trim()),
                percent_encode_userinfo(&self.password)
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

/// Optional independent proxy configuration per protocol.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PerProtocolProxies {
    pub http: Option<ManualProxySpec>,
    pub https: Option<ManualProxySpec>,
    pub ftp: Option<ManualProxySpec>,
    pub socks5: Option<ManualProxySpec>,
}

impl PerProtocolProxies {
    pub fn redacted(&self) -> Self {
        Self {
            http: self.http.as_ref().map(ManualProxySpec::redacted),
            https: self.https.as_ref().map(ManualProxySpec::redacted),
            ftp: self.ftp.as_ref().map(ManualProxySpec::redacted),
            socks5: self.socks5.as_ref().map(ManualProxySpec::redacted),
        }
    }
}

/// Global sliding-window Download Quota configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DownloadQuotaConfig {
    pub enabled: bool,
    pub limit_mb: u64,
    pub window_hours: u32,
}

impl Default for DownloadQuotaConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            limit_mb: 500,
            window_hours: 1,
        }
    }
}

pub fn default_media_panel_extensions() -> Vec<String> {
    [
        "mp4", "mkv", "webm", "flv", "ts", "mp3", "aac", "m4a", "flac", "srt", "vtt",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

/// Browser floating media panel & selection bubble customization.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MediaPanelSettings {
    pub custom_extensions: Vec<String>,
    pub min_size_kb: u64,
    pub excluded_domains: Vec<String>,
    pub capture_audio_players: bool,
    pub show_selection_bubble: bool,
}

impl Default for MediaPanelSettings {
    fn default() -> Self {
        Self {
            custom_extensions: default_media_panel_extensions(),
            min_size_kb: 512,
            excluded_domains: Vec::new(),
            capture_audio_players: true,
            show_selection_bubble: true,
        }
    }
}

/// Per-event notification sound toggle and optional custom audio file path.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SoundEventConfig {
    pub enabled: bool,
    /// Empty path means use the built-in event sound.
    pub sound_path: String,
}

impl Default for SoundEventConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            sound_path: String::new(),
        }
    }
}

/// Independent sound notification configuration for task/queue lifecycle events.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SoundEventsSettings {
    pub task_complete: SoundEventConfig,
    pub task_failed: SoundEventConfig,
    pub queue_complete: SoundEventConfig,
}

/// Desktop client visual theme, preset, typography, and motion preferences.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UiPreferences {
    /// `"system"` | `"light"` | `"dark"`
    pub theme: String,
    /// `"modern"` | `"classic"` | `"high_contrast"`
    pub preset: String,
    pub accent_color: String,
    /// `"comfortable"` | `"compact"` | `"spacious"`
    pub density: String,
    pub font_family: String,
    pub font_size: u16,
    pub reduced_motion: bool,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            preset: "modern".to_string(),
            accent_color: "#2563eb".to_string(),
            density: "comfortable".to_string(),
            font_family: String::new(),
            font_size: 13,
            reduced_motion: false,
        }
    }
}

pub(crate) fn percent_encode_userinfo(raw: &str) -> String {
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
