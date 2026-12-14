use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::settings::ConflictPolicy;

pub use super::media::{
    AntivirusPresetDto, BatchDownloadItem, HealthDiagnosticsDto, MediaProbeResultDto,
    MediaSelectionDto, MediaVariantDto, NativeHostStatusDto, RemuxBackendPreference, SiteRule,
};

pub const MAIN_QUEUE_ID: &str = "main";
pub const DEFAULT_MAIN_QUEUE_MAX_CONCURRENT: usize = 4;
pub const DEFAULT_SYNC_INTERVAL_MINS: u32 = 60;
pub const DEFAULT_RETRY_INTERVAL_SECS: u64 = 30;
pub const DEFAULT_MAX_RETRIES: u32 = 5;

pub fn default_queue_id() -> String {
    MAIN_QUEUE_ID.to_string()
}

pub fn default_sync_interval_mins() -> u32 {
    DEFAULT_SYNC_INTERVAL_MINS
}

pub fn default_retry_interval_secs() -> u64 {
    DEFAULT_RETRY_INTERVAL_SECS
}

pub fn default_max_retries() -> u32 {
    DEFAULT_MAX_RETRIES
}

/// Persistent download category rule mapping file extensions / source domains to a save directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CategoryRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Optional source domain wildcard patterns (e.g. `*.googlevideo.com`); matched before extension rules.
    #[serde(default)]
    pub domain_patterns: Vec<String>,
    #[serde(default)]
    pub save_dir: String,
    #[serde(default)]
    pub sort_order: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfferAction {
    StartNow,
    DownloadLater,
    Reject,
}

/// Interactive resolution choice when an incoming download URL matches an existing task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateUrlAction {
    OpenExisting,
    OverwriteExisting,
    DownloadAsNew,
    Cancel,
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
    #[serde(default)]
    pub prefetched_bytes: u64,
    #[serde(default)]
    pub prefetch_status: Option<String>,
    #[serde(default)]
    pub is_media_stream: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_mode: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub plugin_metadata: std::collections::BTreeMap<String, String>,
}

/// Request payload for `MessageBody::OfferDownload` (flattened at top-level JSON).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OfferDownloadRequest {
    pub browser_download_id: Option<i64>,
    pub url: String,
    #[serde(default)]
    pub final_url: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub mime: Option<String>,
    #[serde(default)]
    pub file_size: Option<u64>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub post_body_b64: Option<String>,
    #[serde(default)]
    pub proxy_override: Option<String>,
    #[serde(default)]
    pub media_selection: Option<MediaSelectionDto>,
    #[serde(default)]
    pub remux_backend: Option<RemuxBackendPreference>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub subdirectory: Option<String>,
    #[serde(default)]
    pub plugin_metadata: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskCompletionAction {
    #[default]
    None,
    OpenFile,
    RevealInFolder,
    ExitApp,
    Sleep,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueCompletionAction {
    #[default]
    None,
    ExitApp,
    Sleep,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueType {
    #[default]
    Download,
    Sync,
}

fn default_schedule_recurring() -> bool {
    true
}

fn default_schedule_days_mask() -> u8 {
    0x7F // All 7 days (Mon=bit0 .. Sun=bit6)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueScheduleDto {
    #[serde(default)]
    pub start_enabled: bool,
    #[serde(default)]
    pub start_time: String,
    #[serde(default)]
    pub stop_enabled: bool,
    #[serde(default)]
    pub stop_time: String,
    #[serde(default = "default_schedule_recurring")]
    pub recurring: bool,
    #[serde(default = "default_schedule_days_mask")]
    pub days_mask: u8,
    #[serde(default)]
    pub start_on_startup: bool,
    /// Optional ISO date (`YYYY-MM-DD`) for one-shot scheduled execution.
    #[serde(default)]
    pub one_time_date: Option<String>,
    #[serde(default)]
    pub wake_from_sleep: bool,
}

impl Default for QueueScheduleDto {
    fn default() -> Self {
        Self {
            start_enabled: false,
            start_time: String::new(),
            stop_enabled: false,
            stop_time: String::new(),
            recurring: true,
            days_mask: 0x7F,
            start_on_startup: false,
            one_time_date: None,
            wake_from_sleep: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentDto {
    pub id: u64,
    pub start: u64,
    pub current: u64,
    pub end: u64,
    pub state: String,
    #[serde(default)]
    pub detail_state: String,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub speed_bps: u64,
    #[serde(default)]
    pub stolen_from: Option<u64>,
    #[serde(default)]
    pub worker_id: Option<usize>,
}

/// Single live daemon trace line rendered in the Workbench terminal pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskTraceEventDto {
    pub ts_unix_ms: i64,
    pub line: String,
}

/// Incremental daemon telemetry & trace payload pushed over IPC for Workbench inspection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskTracePayload {
    pub task_id: String,
    #[serde(default)]
    pub protocol_label: Option<String>,
    #[serde(default)]
    pub probe_summary: Option<String>,
    #[serde(default)]
    pub entries: Vec<TaskTraceEventDto>,
}

/// Entry metadata returned by remote ZIP directory preview (tail HTTP Range inspection).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZipEntryInfoDto {
    pub path: String,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub is_dir: bool,
    pub crc32: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueDto {
    #[serde(default = "default_queue_id")]
    pub queue_id: String,
    pub name: String,
    #[serde(default)]
    pub queue_type: QueueType,
    pub max_concurrent: usize,
    pub running: bool,
    #[serde(default = "default_sync_interval_mins")]
    pub sync_interval_mins: u32,
    #[serde(default = "default_retry_interval_secs")]
    pub retry_interval_secs: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default)]
    pub schedule: QueueScheduleDto,
    #[serde(default)]
    pub completion_action: QueueCompletionAction,
    #[serde(default)]
    pub completion_command: Option<String>,
    #[serde(default)]
    pub force_shutdown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    pub completion_action: TaskCompletionAction,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_attempt_at: Option<i64>,
    #[serde(default)]
    pub retry_count: u32,
    #[serde(default)]
    pub ignore_quota: bool,
    #[serde(default)]
    pub force_sync_without_validator: bool,
    #[serde(default)]
    pub is_live_recording: bool,
    #[serde(default)]
    pub recorded_duration_secs: u64,
    #[serde(default)]
    pub server_last_modified: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub expected_checksum: Option<String>,
    #[serde(default)]
    pub actual_checksum: Option<String>,
    #[serde(default)]
    pub checksum_status: Option<String>,
    #[serde(default)]
    pub post_process_result: Option<String>,
    #[serde(default)]
    pub awaiting_address_refresh: bool,
    /// Non-sensitive custom HTTP headers exposed for task properties editing (ADR-0005).
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub segments: Vec<SegmentDto>,
    /// Negotiated transport / media pipeline label (e.g. `HTTP/2`, `HLS AES-128`, `DASH fMP4`).
    #[serde(default)]
    pub protocol_label: Option<String>,
    /// Last probe status line (e.g. `206 Partial Content (ETag verified)`).
    #[serde(default)]
    pub probe_summary: Option<String>,
    /// Bounded recent daemon trace lines for the Workbench live terminal.
    #[serde(default)]
    pub trace_logs: Vec<TaskTraceEventDto>,
}

/// Filter out sensitive HTTP headers (cookies, auth tokens, API keys) before exposing
/// task headers over IPC broadcasts or properties queries (ADR-0005).
pub fn filter_non_sensitive_headers(
    headers: &HashMap<String, String>,
) -> HashMap<String, String> {
    headers
        .iter()
        .filter(|(k, _)| !is_sensitive_header_name(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

pub fn is_sensitive_header_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "authorization"
            | "proxy-authorization"
            | "cookie"
            | "set-cookie"
            | "x-api-key"
            | "x-auth-token"
            | "x-access-token"
            | "x-csrf-token"
            | "x-xsrf-token"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_sensitive_headers_preserving_safe_headers() {
        let headers = HashMap::from([
            ("Authorization".into(), "Bearer secret".into()),
            ("Proxy-Authorization".into(), "Basic abc".into()),
            ("Cookie".into(), "sid=123".into()),
            ("Set-Cookie".into(), "a=b".into()),
            ("X-Api-Key".into(), "k-999".into()),
            ("Referer".into(), "https://example.com/page".into()),
            ("User-Agent".into(), "ADM/1.0".into()),
            ("Accept-Language".into(), "en-US".into()),
        ]);
        let safe = filter_non_sensitive_headers(&headers);
        assert_eq!(safe.len(), 3);
        assert_eq!(safe.get("Referer").map(String::as_str), Some("https://example.com/page"));
        assert_eq!(safe.get("User-Agent").map(String::as_str), Some("ADM/1.0"));
        assert_eq!(safe.get("Accept-Language").map(String::as_str), Some("en-US"));
    }

    #[test]
    fn legacy_queue_and_category_json_deserialize_with_new_defaults() {
        let cat: CategoryRule =
            serde_json::from_str(r#"{"id":"vid","name":"Video","extensions":["mp4"]}"#).unwrap();
        assert!(cat.domain_patterns.is_empty());

        let q: QueueDto = serde_json::from_str(
            r#"{"queue_id":"main","name":"Main Queue","max_concurrent":4,"running":true}"#,
        )
        .unwrap();
        assert_eq!(q.queue_type, QueueType::Download);
        assert_eq!(q.sync_interval_mins, DEFAULT_SYNC_INTERVAL_MINS);
        assert_eq!(q.retry_interval_secs, DEFAULT_RETRY_INTERVAL_SECS);
        assert_eq!(q.max_retries, DEFAULT_MAX_RETRIES);
        assert!(!q.schedule.start_on_startup);
        assert!(q.schedule.one_time_date.is_none());
        assert!(!q.schedule.wake_from_sleep);
        assert!(q.completion_command.is_none());
        assert!(!q.force_shutdown);
    }
}
