pub mod dto;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::settings::{AppSettings, ConflictPolicy};
pub use dto::{
    default_queue_id, BatchDownloadItem, CategoryRule, DownloadOfferDto, HealthDiagnosticsDto,
    MediaProbeResultDto, MediaSelectionDto, MediaVariantDto, NativeHostStatusDto, OfferAction,
    QueueCompletionAction, QueueDto, QueueScheduleDto, RemuxBackendPreference, SegmentDto,
    SiteRule, TaskCompletionAction, TaskStatusDto, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT,
    MAIN_QUEUE_ID,
};

pub const PROTOCOL_VERSION: u32 = 1;
pub const DEFAULT_WS_PORT: u16 = 17890;
pub const NATIVE_HOST_NAME: &str = adm_platform::setup::NATIVE_HOST_NAME;
pub const WINDOWS_PIPE_NAME: &str = adm_platform::paths::WINDOWS_PIPE_NAME;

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
        #[serde(default)]
        site_rules: Vec<SiteRule>,
        #[serde(default)]
        media_auto_best_quality: bool,
        #[serde(default)]
        force_capture_hotkey: String,
    },
    /// Broadcast to connected extensions/clients whenever capture rules, excluded domains, or Site Rules change.
    ConfigUpdated {
        capture_extensions: Vec<String>,
        excluded_domains: Vec<String>,
        #[serde(default)]
        site_rules: Vec<SiteRule>,
        #[serde(default)]
        media_auto_best_quality: bool,
        #[serde(default)]
        force_capture_hotkey: String,
    },
    ListSiteRules,
    SiteRulesList {
        version: u64,
        rules: Vec<SiteRule>,
    },
    ImportSiteRulesJson {
        json: String,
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
        #[serde(default)]
        expected_checksum: Option<String>,
    },
    /// Batch-submit multiple captured links (e.g., from extension bulk link picker) into a target Queue.
    BatchDownloadFiles {
        items: Vec<BatchDownloadItem>,
        #[serde(default)]
        queue_id: Option<String>,
        #[serde(default)]
        category: Option<String>,
    },
    BatchDownloadResult {
        accepted_count: usize,
        task_ids: Vec<String>,
    },
    /// Export selected tasks, a Queue's tasks, or all tasks to `.txt` or IDM `.ef2` format.
    ExportTasks {
        /// `"txt"` | `"ef2"`
        format: String,
        #[serde(default)]
        task_ids: Vec<String>,
        #[serde(default)]
        queue_id: Option<String>,
    },
    ExportedTasks {
        format: String,
        content: String,
        count: usize,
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
        #[serde(default)]
        expected_checksum: Option<String>,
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
    /// Two-phase media manifest probe returning selectable Media Variants and DRM status.
    ProbeMedia {
        manifest_url: String,
        #[serde(default)]
        headers: HashMap<String, String>,
        #[serde(default)]
        page_title: Option<String>,
    },
    MediaProbeResult {
        result: MediaProbeResultDto,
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
        #[serde(default)]
        selection: Option<MediaSelectionDto>,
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
    CreateQueue {
        name: String,
        #[serde(default)]
        max_concurrent: Option<usize>,
    },
    ConfigureQueue {
        queue_id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        max_concurrent: Option<usize>,
        #[serde(default)]
        schedule: Option<QueueScheduleDto>,
        #[serde(default)]
        completion_action: Option<QueueCompletionAction>,
    },
    DeleteQueue {
        queue_id: String,
    },
    ReorderQueueTasks {
        queue_id: String,
        task_ids: Vec<String>,
    },
    StartQueue {
        queue_id: String,
    },
    StopQueue {
        queue_id: String,
    },
    /// Broadcast before executing a post-completion power action so GUI can display a cancelable countdown.
    PowerActionCountdown {
        countdown_id: String,
        source: String,
        action: QueueCompletionAction,
        remaining_secs: u64,
    },
    CancelPowerAction {
        countdown_id: String,
    },
    PowerActionCancelled {
        countdown_id: String,
    },
    CancelTask {
        task_id: String,
    },
    PauseAllTasks,
    ResumeTask {
        task_id: String,
    },
    RedownloadTask {
        task_id: String,
    },
    /// Initiate Address Refresh for an expired/failed unfinished task: notifies extensions to open
    /// the original Referer page and capture the refreshed URL/headers back into `task_id`.
    BeginAddressRefresh {
        task_id: String,
    },
    CancelAddressRefresh {
        task_id: String,
    },
    /// Sent by a browser extension (or manual client) to supply refreshed URL/headers for `task_id`.
    CompleteAddressRefresh {
        task_id: String,
        new_url: String,
        #[serde(default)]
        headers: HashMap<String, String>,
        #[serde(default)]
        referer: Option<String>,
        #[serde(default)]
        cookies: Option<String>,
        #[serde(default)]
        user_agent: Option<String>,
    },
    AddressRefreshStarted {
        task_id: String,
        #[serde(default)]
        referer: Option<String>,
        filename: String,
        task_kind: String,
    },
    AddressRefreshEnded {
        task_id: String,
        completed: bool,
    },
    OpenTaskFile {
        task_id: String,
    },
    RevealTaskInFolder {
        task_id: String,
    },
    UpdateTaskProperties {
        task_id: String,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        filename: Option<String>,
        #[serde(default)]
        referer: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        headers: Option<HashMap<String, String>>,
        #[serde(default)]
        speed_limit_bps: Option<Option<u64>>,
        #[serde(default)]
        expected_checksum: Option<String>,
    },
    VerifyTaskChecksum {
        task_id: String,
        #[serde(default)]
        expected_checksum: Option<String>,
        #[serde(default)]
        algorithm: Option<String>,
    },
    ChecksumResult {
        task_id: String,
        algorithm: String,
        actual: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        expected: Option<String>,
        status: String,
    },
    MoveTask {
        task_id: String,
        #[serde(default)]
        category: Option<String>,
        #[serde(default)]
        queue_id: Option<String>,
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
    /// Set what action to automatically execute via `OsPlatform` when this task completes.
    SetTaskCompletionAction {
        task_id: String,
        action: TaskCompletionAction,
    },
    /// Resolve a task paused in `"conflict"` state under `ConflictPolicy::Ask`.
    ResolveConflict {
        task_id: String,
        policy: ConflictPolicy,
    },
    /// Broadcast to bring an already-running `adm-gui` window to the foreground.
    FocusGui,
    GetDiagnostics,
    DiagnosticsReport {
        report: HealthDiagnosticsDto,
    },
    InstallNativeHost {
        /// `"chrome"` | `"edge"` | `"brave"` | `"firefox"` | `"all"`
        browser: String,
        #[serde(default)]
        extension_id: Option<String>,
    },
    UninstallNativeHost {
        /// `"chrome"` | `"edge"` | `"brave"` | `"firefox"` | `"all"`
        browser: String,
    },
    SetAutostart {
        enabled: bool,
    },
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
