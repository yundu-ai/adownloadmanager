use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const PROTOCOL_VERSION: u32 = 1;
pub const DEFAULT_WS_PORT: u16 = 17890;
pub const NATIVE_HOST_NAME: &str = "com.adm.downloader";
pub const WINDOWS_PIPE_NAME: &str = r"\\.\pipe\adm-ipc-v1";

/// Canonical message envelope shared across BOTH channels:
/// 1. Primary low-latency channel: Local WebSocket (`ws://127.0.0.1:17890`)
/// 2. Fallback / auto-launch channel: Chrome Native Messaging (`stdio`) -> Named Pipe -> `adm-daemon`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    /// Monotonic sequence number used for async request/response correlation.
    pub seq: u64,
    /// Optional reply-to sequence number when this envelope answers a request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<u64>,
    #[serde(flatten)]
    pub body: MessageBody,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageBody {
    /// Extension handshake sent immediately upon opening WS or Native Messaging port.
    Hello {
        client_version: String,
        browser: String,
        #[serde(default)]
        auth_token: Option<String>,
    },
    /// Daemon handshake response supplying capture rules & WS endpoint info.
    Welcome {
        protocol_version: u32,
        daemon_version: String,
        ws_url: String,
        auth_token: String,
        capture_extensions: Vec<String>,
        excluded_domains: Vec<String>,
    },
    Ping,
    Pong,
    /// Sent by extension from `downloads.onDeterminingFilename` while the browser download is paused.
    OfferDownload {
        browser_download_id: Option<i64>,
        url: String,
        #[serde(default)]
        final_url: Option<String>,
        #[serde(default)]
        filename: Option<String>,
        #[serde(default)]
        mime: Option<String>,
        #[serde(default)]
        file_size: Option<u64>,
        #[serde(default)]
        referer: Option<String>,
        #[serde(default)]
        cookies: Option<String>,
        #[serde(default)]
        user_agent: Option<String>,
        #[serde(default)]
        headers: HashMap<String, String>,
    },
    /// Daemon decision telling the extension whether to `downloads.cancel` or `downloads.resume`.
    DownloadDecision {
        accepted: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        task_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Reported by `content.js` / `document.js` (`ReadableStream.tee()`) when HLS/DASH/MP4 is sniffed.
    MediaDetected {
        tab_id: i64,
        page_url: String,
        #[serde(default)]
        page_title: Option<String>,
        media_url: String,
        media_kind: String, // "hls" | "dash" | "mp4" | "webm"
        #[serde(default)]
        mime: Option<String>,
        #[serde(default)]
        headers: HashMap<String, String>,
        #[serde(default)]
        manifest_preview: Option<String>,
    },
    /// Trigger an HLS or DASH download + lossless remux from the extension popup or UI.
    DownloadMedia {
        manifest_url: String,
        #[serde(default)]
        filename: Option<String>,
        #[serde(default)]
        headers: HashMap<String, String>,
    },
    ListTasks,
    TaskList {
        tasks: Vec<TaskStatusDto>,
    },
    CancelTask {
        task_id: String,
    },
    ResumeTask {
        task_id: String,
    },
    DeleteTask {
        task_id: String,
        #[serde(default)]
        delete_file: bool,
    },
    TaskProgress {
        task_id: String,
        url: String,
        filename: String,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        speed_bps: u64,
        active_workers: usize,
        total_splits: u64,
        status: String,
        #[serde(default)]
        segments: Vec<SegmentDto>,
    },
    Ack {
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentDto {
    pub id: u64,
    pub start: u64,
    pub current: u64,
    pub end: u64,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskStatusDto {
    pub task_id: String,
    pub url: String,
    pub filename: String,
    pub output_path: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub task_kind: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub active_workers: usize,
    pub total_splits: u64,
    pub status: String,
    #[serde(default)]
    pub segments: Vec<SegmentDto>,
}

impl Envelope {
    pub fn request(seq: u64, body: MessageBody) -> Self {
        Self {
            seq,
            reply_to: None,
            body,
        }
    }

    pub fn reply(seq: u64, reply_to: u64, body: MessageBody) -> Self {
        Self {
            seq,
            reply_to: Some(reply_to),
            body,
        }
    }
}

pub fn default_capture_extensions() -> Vec<String> {
    [
        "zip", "rar", "7z", "tar", "gz", "xz", "exe", "msi", "iso", "dmg", "mp4", "mkv", "webm",
        "mp3", "flac", "pdf", "apk", "bin",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}
