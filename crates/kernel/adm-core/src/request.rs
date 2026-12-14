use reqwest::Method;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::time::Duration;

use crate::auth::HttpAuth;
use crate::conflict::ConflictPolicy;
use crate::error::{AdmError, Result};
use crate::ftp::FtpDataMode;
use crate::scheduler::Segment;

/// Configuration for a single download task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadRequest {
    pub url: String,
    pub output_path: PathBuf,
    #[serde(default = "default_method")]
    pub method: String,
    #[serde(default)]
    pub body: Option<Vec<u8>>,
    #[serde(default)]
    pub auth: Option<HttpAuth>,
    /// Optional per-task proxy override (e.g. forwarded from browser extension); still obeys bypass rules.
    #[serde(default)]
    pub proxy_override: Option<String>,
    /// FTP transfer mode (`auto` = passive with active fallback, `passive`, or `active`).
    #[serde(default)]
    pub ftp_mode: FtpDataMode,
    #[serde(default = "default_stall_timeout_secs")]
    pub stall_timeout_secs: u64,
    #[serde(default)]
    pub stall_timeout_ms: Option<u64>,
    #[serde(default = "default_connections")]
    pub max_connections: usize,
    #[serde(default = "default_min_split_size")]
    pub min_split_size: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default)]
    pub speed_limit_bps: Option<u64>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default = "default_resume")]
    pub resume: bool,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    /// When true, allow probe's `Content-Disposition`/URL filename to override `output_path`'s
    /// file name before pre-download conflict checks and transfer begin.
    #[serde(default)]
    pub allow_probe_filename_override: bool,
    /// Optional independent temporary directory for `.admpart` and `.admpart.adm.json`.
    /// When `None` or empty, writes directly beside `output_path` (zero-copy default).
    #[serde(default)]
    pub temp_dir: Option<PathBuf>,
    /// When true, allow resuming even if server `Last-Modified` changed while size & strong ETag match,
    /// and omit `Last-Modified` fallback in `If-Range`.
    #[serde(default)]
    pub ignore_server_mtime_on_resume: bool,
    /// When true, set finalized local file modification time from server `Last-Modified`.
    #[serde(default)]
    pub set_file_mtime_from_server: bool,
}

fn default_method() -> String {
    "GET".to_string()
}
fn default_stall_timeout_secs() -> u64 {
    15
}
fn default_connections() -> usize {
    8
}
fn default_min_split_size() -> u64 {
    512 * 1024
}
fn default_max_retries() -> u32 {
    5
}
fn default_resume() -> bool {
    true
}

impl DownloadRequest {
    pub fn new(url: impl Into<String>, output_path: impl Into<PathBuf>) -> Self {
        Self {
            url: url.into(),
            output_path: output_path.into(),
            method: default_method(),
            body: None,
            auth: None,
            proxy_override: None,
            ftp_mode: FtpDataMode::Auto,
            stall_timeout_secs: default_stall_timeout_secs(),
            stall_timeout_ms: None,
            max_connections: default_connections(),
            min_split_size: default_min_split_size(),
            max_retries: default_max_retries(),
            speed_limit_bps: None,
            headers: HashMap::new(),
            resume: true,
            conflict_policy: ConflictPolicy::default(),
            allow_probe_filename_override: false,
            temp_dir: None,
            ignore_server_mtime_on_resume: false,
            set_file_mtime_from_server: false,
        }
    }

    pub fn effective_temp_dir(&self) -> Option<&Path> {
        self.temp_dir
            .as_deref()
            .filter(|p| !p.as_os_str().is_empty())
    }

    pub fn with_proxy_override(mut self, proxy: impl Into<String>) -> Self {
        let trimmed = proxy.into();
        self.proxy_override = (!trimmed.trim().is_empty()).then_some(trimmed);
        self
    }

    pub fn with_ftp_mode(mut self, mode: FtpDataMode) -> Self {
        self.ftp_mode = mode;
        self
    }

    pub fn effective_stall_timeout(&self) -> Duration {
        if let Some(ms) = self.stall_timeout_ms {
            Duration::from_millis(ms.max(50))
        } else {
            Duration::from_secs(self.stall_timeout_secs.max(1))
        }
    }

    pub(crate) fn parsed_method(&self) -> Result<Method> {
        let trimmed = self.method.trim();
        if trimmed.is_empty() {
            return Ok(Method::GET);
        }
        Method::from_bytes(trimmed.to_ascii_uppercase().as_bytes())
            .map_err(|e| AdmError::Protocol(format!("invalid HTTP method '{}': {e}", self.method)))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub active_workers: usize,
    pub total_splits: u64,
    pub segments: Vec<Segment>,
    #[serde(default)]
    pub segment_speeds: HashMap<u64, u64>,
    #[serde(default)]
    pub protocol_label: Option<String>,
    #[serde(default)]
    pub probe_summary: Option<String>,
    #[serde(default)]
    pub trace_events: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadSummary {
    pub final_url: String,
    pub output_path: PathBuf,
    pub total_bytes: u64,
    pub elapsed_ms: u64,
    pub total_splits: u64,
    pub used_dynamic_segmentation: bool,
    pub resumed_from_checkpoint: bool,
    #[serde(default)]
    pub skipped: bool,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
}
