use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::dto::*;
use super::grabber::*;
use super::plugin::*;
use super::publish::*;
use super::publish_task::*;
use super::subtitle::*;
use super::tools::*;
use crate::settings::{AppSettings, ConflictPolicy, MediaPanelSettings};

fn default_bypass_capture_hotkey() -> String {
    "Alt".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageBody {
    /// Extension or GUI client handshake sent upon opening WS or Native Messaging port.
    Hello {
        client_version: String,
        browser: String,
        #[serde(default)] auth_token: Option<String>,
    },
    /// Daemon handshake response supplying capture rules & WS endpoint info.
    Welcome {
        protocol_version: u32,
        daemon_version: String,
        ws_url: String,
        auth_token: String,
        capture_extensions: Vec<String>,
        excluded_domains: Vec<String>,
        #[serde(default)] site_rules: Vec<SiteRule>,
        #[serde(default)] capture_rules: Vec<CaptureRuleDto>,
        #[serde(default)] media_auto_best_quality: bool,
        #[serde(default)] force_capture_hotkey: String,
        #[serde(default = "default_bypass_capture_hotkey")] bypass_capture_hotkey: String,
        #[serde(default)] media_panel: MediaPanelSettings,
        #[serde(default)] subtitle_preferences: SubtitlePreferences,
    },
    /// Broadcast to connected extensions/clients whenever capture rules, excluded domains, or Site Rules change.
    ConfigUpdated {
        capture_extensions: Vec<String>,
        excluded_domains: Vec<String>,
        #[serde(default)] site_rules: Vec<SiteRule>,
        #[serde(default)] capture_rules: Vec<CaptureRuleDto>,
        #[serde(default)] media_auto_best_quality: bool,
        #[serde(default)] force_capture_hotkey: String,
        #[serde(default = "default_bypass_capture_hotkey")] bypass_capture_hotkey: String,
        #[serde(default)] media_panel: MediaPanelSettings,
        #[serde(default)] subtitle_preferences: SubtitlePreferences,
    },
    ListSiteRules,
    SiteRulesList { version: u64, rules: Vec<SiteRule> },
    ImportSiteRulesJson { json: String },
    ListPlugins,
    PluginsList(PluginsListPayload),
    PluginsUpdated(PluginsListPayload),
    SetPluginEnabled(SetPluginEnabledRequest),
    ApprovePluginPermissions(ApprovePluginPermissionsRequest),
    RevokePluginPermissions(RevokePluginPermissionsRequest),
    UpdatePluginSettings(UpdatePluginSettingsRequest),
    ReloadPlugins,
    ImportPlugin(ImportPluginRequest),
    PluginActionResult(PluginActionResultDto),
    EnrichCapture(CaptureEnrichRequestDto),
    CaptureEnriched(CaptureEnrichResponseDto),
    ResolveUrlWithPlugins(PluginResolveUrlRequestDto),
    UrlResolved(PluginResolveUrlResultDto),
    Ping,
    Pong,
    /// Sent by extension from `downloads.onDeterminingFilename` while the browser download is paused.
    OfferDownload {
        browser_download_id: Option<i64>,
        url: String,
        #[serde(default)] final_url: Option<String>,
        #[serde(default)] filename: Option<String>,
        #[serde(default)] mime: Option<String>,
        #[serde(default)] file_size: Option<u64>,
        #[serde(default)] referer: Option<String>,
        #[serde(default)] cookies: Option<String>,
        #[serde(default)] user_agent: Option<String>,
        #[serde(default)] headers: HashMap<String, String>,
        #[serde(default)] method: Option<String>,
        #[serde(default)] post_body_b64: Option<String>,
        #[serde(default)] proxy_override: Option<String>,
        #[serde(default)] media_selection: Option<MediaSelectionDto>,
        #[serde(default)] remux_backend: Option<RemuxBackendPreference>,
    },
    /// Explicit direct file download request initiated from GUI or CLI.
    DownloadFile {
        url: String,
        #[serde(default)] filename: Option<String>,
        #[serde(default)] headers: HashMap<String, String>,
        #[serde(default)] max_connections: Option<usize>,
        #[serde(default)] speed_limit_bps: Option<u64>,
        #[serde(default)] conflict_policy: Option<ConflictPolicy>,
        #[serde(default)] method: Option<String>,
        #[serde(default)] post_body_b64: Option<String>,
        #[serde(default)] expected_checksum: Option<String>,
        #[serde(default)] proxy_override: Option<String>,
        #[serde(default)] save_dir: Option<String>,
        #[serde(default)] queue_id: Option<String>,
        #[serde(default)] start_now: Option<bool>,
        #[serde(default)] completion_action: Option<TaskCompletionAction>,
    },
    /// Preview directory entries of a remote ZIP archive via tail HTTP Range without downloading payloads.
    PreviewRemoteZip {
        url: String,
        #[serde(default)] headers: HashMap<String, String>,
        #[serde(default)] proxy_override: Option<String>,
    },
    RemoteZipPreviewResult {
        url: String,
        total_bytes: u64,
        entries: Vec<ZipEntryInfoDto>,
    },
    /// Batch-submit multiple captured links (e.g., from extension bulk link picker) into a target Queue.
    BatchDownloadFiles {
        items: Vec<BatchDownloadItem>,
        #[serde(default)] queue_id: Option<String>,
        #[serde(default)] category: Option<String>,
    },
    /// Parse arbitrary clipboard text (plain URLs, mixed prose, or `.ef2`) and enqueue all extracted links.
    BatchImportClipboard {
        text: String,
        #[serde(default)] queue_id: Option<String>,
        #[serde(default)] category: Option<String>,
        #[serde(default)] start_now: bool,
    },
    BatchDownloadResult {
        accepted_count: usize,
        task_ids: Vec<String>,
    },
    /// Broadcast when an incoming download matches an existing task's normalized URL under `Ask` policy.
    DuplicateUrlDetected {
        pending_id: String,
        url: String,
        existing_task_id: String,
        existing_filename: String,
        existing_status: String,
        existing_output_path: String,
        suggested_filename: String,
        #[serde(default, skip_serializing_if = "Option::is_none")] browser_download_id: Option<i64>,
    },
    /// Client response to a pending `DuplicateUrlDetected` prompt.
    ResolveDuplicateUrl {
        pending_id: String,
        action: DuplicateUrlAction,
    },
    /// Reply & broadcast once a pending duplicate URL decision has been resolved.
    DuplicateUrlResolved {
        pending_id: String,
        action: DuplicateUrlAction,
        #[serde(default, skip_serializing_if = "Option::is_none")] task_id: Option<String>,
    },
    /// Export selected tasks, a Queue's tasks, or all tasks to `.txt` or IDM `.ef2` format.
    ExportTasks {
        /// `"txt"` | `"ef2"`
        format: String,
        #[serde(default)] task_ids: Vec<String>,
        #[serde(default)] queue_id: Option<String>,
    },
    ExportedTasks {
        format: String,
        content: String,
        count: usize,
    },
    /// Daemon decision telling the caller whether a download was accepted and its task ID.
    DownloadDecision {
        accepted: bool,
        #[serde(skip_serializing_if = "Option::is_none")] task_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")] reason: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] offer_id: Option<String>,
        #[serde(default)] pending_confirmation: bool,
    },
    /// Broadcast by daemon when a new Download Offer awaits user confirmation in the GUI.
    DownloadOfferPending { offer: DownloadOfferDto },
    /// Sent by a desktop client to accept (start now / download later) or reject a Download Offer.
    RespondDownloadOffer {
        offer_id: String,
        action: OfferAction,
        #[serde(default)] filename: Option<String>,
        #[serde(default)] category: Option<String>,
        #[serde(default)] save_dir: Option<String>,
        #[serde(default)] queue_id: Option<String>,
        #[serde(default)] conflict_policy: Option<ConflictPolicy>,
        #[serde(default)] description: Option<String>,
        #[serde(default)] expected_checksum: Option<String>,
        #[serde(default)] open_publish_draft_on_complete: bool,
    },
    /// Broadcast by daemon once a pending Download Offer is accepted or rejected.
    DownloadOfferResolved {
        offer_id: String,
        #[serde(default)] browser_download_id: Option<i64>,
        accepted: bool,
        action: OfferAction,
        #[serde(skip_serializing_if = "Option::is_none")] task_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")] reason: Option<String>,
    },
    ListPendingOffers,
    PendingOffersList { offers: Vec<DownloadOfferDto> },
    /// Reported by `content.js` / `document.js` (`ReadableStream.tee()`) when HLS/DASH/MP4 is sniffed.
    MediaDetected {
        tab_id: i64,
        page_url: String,
        #[serde(default)] page_title: Option<String>,
        media_url: String,
        media_kind: String, // "hls" | "dash" | "mp4" | "webm"
        #[serde(default)] mime: Option<String>,
        #[serde(default)] headers: HashMap<String, String>,
        #[serde(default)] manifest_preview: Option<String>,
    },
    /// Two-phase media manifest probe returning selectable Media Variants and DRM status.
    ProbeMedia {
        manifest_url: String,
        #[serde(default)] headers: HashMap<String, String>,
        #[serde(default)] page_title: Option<String>,
    },
    MediaProbeResult { result: MediaProbeResultDto },
    /// Trigger an HLS or DASH download + lossless remux from the extension popup or UI.
    DownloadMedia {
        manifest_url: String,
        #[serde(default)] filename: Option<String>,
        #[serde(default)] headers: HashMap<String, String>,
        #[serde(default)] remux_backend: RemuxBackendPreference,
        #[serde(default)] selection: Option<MediaSelectionDto>,
        #[serde(default)] proxy_override: Option<String>,
        #[serde(default)] save_dir: Option<String>,
        #[serde(default)] queue_id: Option<String>,
        #[serde(default)] start_now: Option<bool>,
        #[serde(default)] completion_action: Option<TaskCompletionAction>,
    },
    /// Stop an active Live Recording task and immediately remux all recorded fragments to disk.
    StopLiveRecording { task_id: String },
    ListTasks,
    TaskList { tasks: Vec<TaskStatusDto> },
    ListQueues,
    QueueList { queues: Vec<QueueDto> },
    UpdateQueue { queue_id: String, max_concurrent: usize },
    CreateQueue {
        name: String,
        #[serde(default)] max_concurrent: Option<usize>,
        #[serde(default)] queue_type: QueueType,
        #[serde(default)] sync_interval_mins: Option<u32>,
    },
    ConfigureQueue {
        queue_id: String,
        #[serde(default)] name: Option<String>,
        #[serde(default)] queue_type: Option<QueueType>,
        #[serde(default)] max_concurrent: Option<usize>,
        #[serde(default)] sync_interval_mins: Option<u32>,
        #[serde(default)] retry_interval_secs: Option<u64>,
        #[serde(default)] max_retries: Option<u32>,
        #[serde(default)] schedule: Option<QueueScheduleDto>,
        #[serde(default)] completion_action: Option<QueueCompletionAction>,
        #[serde(default)] completion_command: Option<String>,
        #[serde(default)] force_shutdown: Option<bool>,
    },
    DeleteQueue { queue_id: String },
    ReorderQueueTasks { queue_id: String, task_ids: Vec<String> },
    StartQueue { queue_id: String },
    StopQueue { queue_id: String },
    /// Immediately run a unidirectional sync probe pass on a `Sync` Queue.
    TriggerSyncQueue { queue_id: String },
    /// Broadcast per-task outcome of a `Sync` Queue check.
    SyncQueueEvent {
        queue_id: String,
        task_id: String,
        outcome: String,
        message: String,
    },
    /// Broadcast before executing a post-completion power action so GUI can display a cancelable countdown.
    PowerActionCountdown {
        countdown_id: String,
        source: String,
        action: QueueCompletionAction,
        remaining_secs: u64,
    },
    CancelPowerAction { countdown_id: String },
    PowerActionCancelled { countdown_id: String },
    CancelTask { task_id: String },
    PauseAllTasks,
    ResumeTask { task_id: String },
    RedownloadTask { task_id: String },
    /// Initiate Address Refresh for an expired/failed unfinished task.
    BeginAddressRefresh { task_id: String },
    CancelAddressRefresh { task_id: String },
    /// Sent by a browser extension (or manual client) to supply refreshed URL/headers for `task_id`.
    CompleteAddressRefresh {
        task_id: String,
        new_url: String,
        #[serde(default)] headers: HashMap<String, String>,
        #[serde(default)] referer: Option<String>,
        #[serde(default)] cookies: Option<String>,
        #[serde(default)] user_agent: Option<String>,
        #[serde(default)] method: Option<String>,
        #[serde(default)] post_body_b64: Option<String>,
    },
    AddressRefreshStarted {
        task_id: String,
        #[serde(default)] referer: Option<String>,
        filename: String,
        task_kind: String,
    },
    AddressRefreshEnded { task_id: String, completed: bool },
    OpenTaskFile { task_id: String },
    RevealTaskInFolder { task_id: String },
    UpdateTaskProperties {
        task_id: String,
        #[serde(default)] url: Option<String>,
        #[serde(default)] filename: Option<String>,
        #[serde(default)] save_dir: Option<String>,
        #[serde(default)] referer: Option<String>,
        #[serde(default)] description: Option<String>,
        #[serde(default)] headers: Option<HashMap<String, String>>,
        #[serde(default)] speed_limit_bps: Option<Option<u64>>,
        #[serde(default)] expected_checksum: Option<String>,
        #[serde(default)] force_sync_without_validator: Option<bool>,
        #[serde(default)] ignore_quota: Option<bool>,
    },
    /// Relocate one or more tasks (completed files or unfinished artifacts) to `target_dir`.
    BatchChangeSaveDir {
        task_ids: Vec<String>,
        target_dir: String,
    },
    VerifyTaskChecksum {
        task_id: String,
        #[serde(default)] expected_checksum: Option<String>,
        #[serde(default)] algorithm: Option<String>,
    },
    ChecksumResult {
        task_id: String,
        algorithm: String,
        actual: String,
        #[serde(skip_serializing_if = "Option::is_none")] expected: Option<String>,
        status: String,
    },
    MoveTask {
        task_id: String,
        #[serde(default)] category: Option<String>,
        #[serde(default)] queue_id: Option<String>,
    },
    DeleteTask { task_id: String, #[serde(default)] delete_file: bool },
    DeleteAllTasks { #[serde(default)] delete_files: bool },
    /// Remove only completed/skipped tasks from store & memory without touching unfinished tasks.
    ClearCompletedTasks { #[serde(default)] delete_files: bool },
    GetSettings,
    SettingsSnapshot { settings: AppSettings, resolved_proxy: String },
    UpdateSettings { settings: AppSettings },
    /// Persist a domain/URL pattern into `settings.media_panel.excluded_domains` and hot-push `ConfigUpdated`.
    ExcludeMediaPanelDomain { domain: String },
    SettingsUpdated { settings: AppSettings, resolved_proxy: String },
    /// Evaluate the active proxy/PAC/per-protocol/bypass route for a sample URL.
    TestProxyRoute { url: String },
    /// Result of evaluating the active proxy routing rules against a sample URL.
    ProxyRouteTestResult {
        url: String,
        resolved_route: String,
        bypassed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")] error: Option<String>,
    },
    ListCategories,
    CategoryList { categories: Vec<CategoryRule> },
    UpsertCategory { category: CategoryRule },
    DeleteCategory { id: String },
    /// Dynamically toggle and/or adjust the shared global Speed Limiter at runtime.
    SetGlobalSpeedLimiter { enabled: bool, limit_kbps: u64 },
    /// Query current sliding-window Download Quota usage and quota-paused task IDs.
    GetQuotaStatus,
    /// Snapshot or broadcast of global sliding-window Download Quota usage.
    QuotaStatus {
        enabled: bool,
        used_bytes: u64,
        limit_bytes: u64,
        remaining_bytes: u64,
        window_secs: u64,
        reset_in_secs: u64,
        #[serde(default)] quota_paused_task_ids: Vec<String>,
    },
    /// Dynamically set or clear a per-task speed limit override (in bytes/sec; `None` = unlimited).
    SetTaskSpeedLimit { task_id: String, rate_bps: Option<u64> },
    /// Set what action to automatically execute via `OsPlatform` when this task completes.
    SetTaskCompletionAction { task_id: String, action: TaskCompletionAction },
    /// Resolve a task paused in `"conflict"` state under `ConflictPolicy::Ask`.
    ResolveConflict { task_id: String, policy: ConflictPolicy },
    /// Broadcast to bring an already-running `adm-desktop` window to the foreground.
    FocusGui,
    GetDiagnostics,
    DiagnosticsReport { report: HealthDiagnosticsDto },
    InstallNativeHost {
        /// `"chrome"` | `"edge"` | `"brave"` | `"opera"` | `"firefox"` | `"all"`
        browser: String,
        #[serde(default)] extension_id: Option<String>,
    },
    UninstallNativeHost {
        /// `"chrome"` | `"edge"` | `"brave"` | `"opera"` | `"firefox"` | `"all"`
        browser: String,
    },
    SetAutostart { enabled: bool },
    ListGrabberProjects,
    GrabberProjectsList { projects: Vec<GrabberProjectStatusDto> },
    SaveGrabberProject { config: GrabberProjectConfigDto },
    DeleteGrabberProject { project_id: String },
    StartGrabberProject { project_id: String },
    StopGrabberProject { project_id: String },
    GrabberProjectUpdate { project: GrabberProjectStatusDto },
    EnqueueGrabberResources {
        project_id: String,
        resource_urls: Vec<String>,
        #[serde(default)] target_dir: Option<String>,
        #[serde(default)] layout_mode: Option<GrabberLayoutMode>,
        #[serde(default)] queue_id: Option<String>,
    },
    ListGrabberTemplates,
    GrabberTemplatesList { templates: Vec<GrabberTemplateDto> },
    SaveGrabberTemplate { template: GrabberTemplateDto },
    DeleteGrabberTemplate { template_id: String },
    SyncGrabberCookie {
        #[serde(default)] project_id: Option<String>,
        site_url: String,
        cookie_header: String,
    },
    FinalizeGrabberMirror { project_id: String },
    SubtitlesDetected(SubtitlesDetectedPayload),
    DownloadSubtitles(DownloadSubtitlesRequest),
    SubtitlesDownloadResult(DownloadSubtitlesResult),
    DownloadVideoWithSubtitles(DownloadVideoWithSubtitlesRequest),
    FetchSubtitlesFromUrl(FetchSubtitlesFromUrlRequest),
    OpenDownSubFallback(OpenDownSubRequest),
    DownSubSessionStarted(DownSubSessionDto),
    ListExternalTools,
    ExternalToolsList { tools: Vec<ExternalToolStatusDto> },
    InstallExternalTool(InstallExternalToolRequest),
    ExternalToolProgress(ExternalToolProgressEvent),
    SetExternalToolPath(SetExternalToolPathRequest),
    ListPublishAccounts,
    PublishAccountsList { accounts: Vec<PublishAccountDto> },
    CreatePublishAccount(CreatePublishAccountRequest),
    UpdatePublishAccount(UpdatePublishAccountRequest),
    DeletePublishAccount { account_id: String },
    StartPublishAccountLogin(StartPublishAccountLoginRequest),
    CancelPublishAccountLogin { session_id: String },
    RefreshPublishAccountStatus(RefreshPublishAccountRequest),
    LogoutPublishAccount(LogoutPublishAccountRequest),
    PublishAccountAuthUpdate(PublishAccountAuthEvent),
    ListDouyinPublishedVideos(ListDouyinVideosRequest),
    DouyinPublishedVideosResult(DouyinVideoListResult),
    ListPublishTasks,
    PublishTasksList { tasks: Vec<PublishTaskDto> },
    SubmitPublishDraft(SubmitPublishDraftRequest),
    PublishTaskUpdate { task: PublishTaskDto },
    CancelPublishTask { publish_task_id: String },
    RetryPublishTask { publish_task_id: String },
    DeletePublishTask { publish_task_id: String },
    SetTaskPublishDraftOnComplete { task_id: String, enabled: bool },
    PublishDraftPrompt(PublishDraftPromptEvent),
    DeleteBilibiliDynamic { account_id: String, dynamic_id: String },
    TriggerManualPublishHandoff { publish_task_id: String },
    CompleteManualPublishTask(CompleteManualPublishRequest),
    TaskProgress {
        task_id: String,
        url: String,
        filename: String,
        #[serde(default)] output_path: String,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        speed_bps: u64,
        active_workers: usize,
        total_splits: u64,
        status: String,
        #[serde(default)] is_live_recording: bool,
        #[serde(default)] recorded_duration_secs: u64,
        #[serde(default)] segments: Vec<SegmentDto>,
    },
    Ack {
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")] message: Option<String>,
    },
    Error {
        code: String,
        message: String,
    },
}
