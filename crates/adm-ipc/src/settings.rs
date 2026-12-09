use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SiteLogin {
    pub pattern: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub domain: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppSettings {
    /// UI language code: `"zh-CN"` or `"en"`.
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
    /// `"system"` | `"direct"` | `"manual"`
    pub proxy_mode: String,
    /// `"http"` | `"https"` | `"socks5h"`
    pub proxy_scheme: String,
    pub proxy_host: String,
    pub proxy_port: String,
    pub proxy_username: String,
    pub proxy_password: String,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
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
            conflict_policy: ConflictPolicy::default(),
        }
    }
}

impl AppSettings {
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
            format!("{}:{}@", self.proxy_username.trim(), self.proxy_password)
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
