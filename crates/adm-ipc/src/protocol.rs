use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::settings::{AppSettings, ConflictPolicy};

pub const PROTOCOL_VERSION: u32 = 1;
pub const DEFAULT_WS_PORT: u16 = 17890;
pub const NATIVE_HOST_NAME: &str = "com.adm.downloader";
pub const WINDOWS_PIPE_NAME: &str = adm_platform::paths::WINDOWS_PIPE_NAME;
pub const MAIN_QUEUE_ID: &str = "main";
pub const DEFAULT_MAIN_QUEUE_MAX_CONCURRENT: usize = 4;

pub fn default_queue_id() -> String {
    MAIN_QUEUE_ID.to_string()
}

/// Canonical message envelope shared across BOTH channels:
/// 1. Primary low-latency channel: Local WebSocket (`ws://127.0.0.1:17890`)
/// 2. Fallback / auto-launch channel: Chrome/Firefox Native Messaging (`stdio`) -> Local Socket -> `adm-daemon`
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

/// Persistent download category rule mapping file extensions to a save directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CategoryRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub save_dir: String,
    #[serde(default)]
    pub sort_order: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemuxBackendPreference {
    #[default]
    Auto,
    Native,
    Ffmpeg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfferAction {
    StartNow,
    DownloadLater,
    Reject,
}

/// Pending Download Offer pushed to desktop clients for pre-download confirmation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadOfferDto {
    pub offer_id: String,
    #[serde(default)]
    pub browser_download_id: Option<i64>,
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub mime: Option<String>,
    #[serde(default)]
    pub file_size: Option<u64>,
    #[serde(default)]
    pub supports_range: Option<bool>,
    pub category: String,
    pub save_dir: String,
    #[serde(default = "default_queue_id")]
    pub queue_id: String,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub method: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageBody {
    /// Extension or GUI client handshake sent upon opening WS or Native Messaging port.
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
        #[serde(default)]
        method: Option<String>,
        #[serde(default)]
        post_body_b64: Option<String>,
    },
    /// Explicit direct file download request initiated from GUI or CLI.
    DownloadFile {
        url: String,
        #[serde(default)]
        filename: Option<String>,
        #[serde(default)]
        headers: HashMap<String, String>,
        #[serde(default)]
        max_connections: Option<usize>,
        #[serde(default)]
        speed_limit_bps: Option<u64>,
        #[serde(default)]
        conflict_policy: Option<ConflictPolicy>,
        #[serde(default)]
        method: Option<String>,
        #[serde(default)]
        post_body_b64: Option<String>,
    },
    /// Daemon decision telling the caller whether a download was accepted and its task ID.
    DownloadDecision {
        accepted: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        task_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offer_id: Option<String>,
        #[serde(default)]
        pending_confirmation: bool,
    },
    /// Broadcast by daemon when a new Download Offer awaits user confirmation in the GUI.
    DownloadOfferPending {
        offer: DownloadOfferDto,
    },
    /// Sent by a desktop client to accept (start now / download later) or reject a Download Offer.
    RespondDownloadOffer {
        offer_id: String,
        action: OfferAction,
        #[serde(default)]
        filename: Option<String>,
        #[serde(default)]
        category: Option<String>,
        #[serde(default)]
        save_dir: Option<String>,
        #[serde(default)]
        queue_id: Option<String>,
        #[serde(default)]
        conflict_policy: Option<ConflictPolicy>,
    },
    /// Broadcast by daemon once a pending Download Offer is accepted or rejected.
    DownloadOfferResolved {
        offer_id: String,
        #[serde(default)]
        browser_download_id: Option<i64>,
        accepted: bool,
        action: OfferAction,
        #[serde(skip_serializing_if = "Option::is_none")]
        task_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    ListPendingOffers,
    PendingOffersList {
        offers: Vec<DownloadOfferDto>,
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
        #[serde(default)]
        remux_backend: RemuxBackendPreference,
    },
    ListTasks,
    TaskList {
        tasks: Vec<TaskStatusDto>,
    },
    ListQueues,
    QueueList {
        queues: Vec<QueueDto>,
    },
    UpdateQueue {
        queue_id: String,
        max_concurrent: usize,
    },
    StartQueue {
        queue_id: String,
    },
    StopQueue {
        queue_id: String,
    },
    CancelTask {
        task_id: String,
    },
    PauseAllTasks,
    ResumeTask {
        task_id: String,
    },
    DeleteTask {
        task_id: String,
        #[serde(default)]
        delete_file: bool,
    },
    DeleteAllTasks {
        #[serde(default)]
        delete_files: bool,
    },
    GetSettings,
    SettingsSnapshot {
        settings: AppSettings,
        resolved_proxy: String,
    },
    UpdateSettings {
        settings: AppSettings,
    },
    SettingsUpdated {
        settings: AppSettings,
        resolved_proxy: String,
    },
    ListCategories,
    CategoryList {
        categories: Vec<CategoryRule>,
    },
    UpsertCategory {
        category: CategoryRule,
    },
    DeleteCategory {
        id: String,
    },
    /// Dynamically toggle and/or adjust the shared global Speed Limiter at runtime.
    SetGlobalSpeedLimiter {
        enabled: bool,
        limit_kbps: u64,
    },
    /// Dynamically set or clear a per-task speed limit override (in bytes/sec; `None` = unlimited).
    SetTaskSpeedLimit {
        task_id: String,
        rate_bps: Option<u64>,
    },
    /// Resolve a task paused in `"conflict"` state under `ConflictPolicy::Ask`.
    ResolveConflict {
        task_id: String,
        policy: ConflictPolicy,
    },
    /// Broadcast to bring an already-running `adm-gui` window to the foreground.
    FocusGui,
    TaskProgress {
        task_id: String,
        url: String,
        filename: String,
        #[serde(default)]
        output_path: String,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueDto {
    #[serde(default = "default_queue_id")]
    pub queue_id: String,
    pub name: String,
    pub max_concurrent: usize,
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskStatusDto {
    pub task_id: String,
    pub url: String,
    pub filename: String,
    pub output_path: String,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_queue_id")]
    pub queue_id: String,
    #[serde(default)]
    pub queue_order: i64,
    #[serde(default)]
    pub task_kind: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub active_workers: usize,
    pub total_splits: u64,
    pub status: String,
    #[serde(default)]
    pub speed_limit_bps: Option<u64>,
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

/// Returns true if a task status string represents an actively running download or remux stage.
pub fn is_active_task_status(status: &str) -> bool {
    status.starts_with("downloading") || status == "remuxing" || status == "fetching manifest"
}
