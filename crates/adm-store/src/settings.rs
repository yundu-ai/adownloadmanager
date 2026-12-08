use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::Result;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppSettings {
    /// UI language code: `"zh-CN"` or `"en"`.
    pub language: String,
    pub download_dir: String,
    pub default_max_connections: usize,
    pub global_speed_limit_kbps: u64,
    pub default_user_agent: String,
    pub capture_extensions: Vec<String>,
    pub excluded_domains: Vec<String>,
    /// `"system"` | `"direct"` | `"manual"`
    pub proxy_mode: String,
    /// `"http"` | `"https"` | `"socks5h"`
    pub proxy_scheme: String,
    pub proxy_host: String,
    pub proxy_port: String,
    pub proxy_username: String,
    pub proxy_password: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "zh-CN".to_string(),
            download_dir: default_download_dir().display().to_string(),
            default_max_connections: 8,
            global_speed_limit_kbps: 0,
            default_user_agent: default_user_agent(),
            capture_extensions: default_capture_extensions(),
            excluded_domains: default_excluded_domains(),
            proxy_mode: "system".to_string(),
            proxy_scheme: "http".to_string(),
            proxy_host: "127.0.0.1".to_string(),
            proxy_port: "7897".to_string(),
            proxy_username: String::new(),
            proxy_password: String::new(),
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
    std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Downloads").join("ADM"))
        .unwrap_or_else(|| PathBuf::from("downloads"))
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

pub(crate) fn init_settings_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS app_settings (
            key TEXT PRIMARY KEY,
            value_json TEXT NOT NULL
        );",
    )?;
    Ok(())
}

pub(crate) fn load_settings_from_conn(conn: &Connection) -> Result<AppSettings> {
    let mut stmt = conn.prepare("SELECT value_json FROM app_settings WHERE key = 'main'")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let json: String = row.get(0)?;
        if let Ok(parsed) = serde_json::from_str::<AppSettings>(&json) {
            return Ok(parsed);
        }
    }
    Ok(AppSettings::default())
}

pub(crate) fn save_settings_to_conn(conn: &Connection, settings: &AppSettings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings)?;
    conn.execute(
        "INSERT INTO app_settings (key, value_json) VALUES ('main', ?1)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
        params![json],
    )?;
    Ok(())
}
