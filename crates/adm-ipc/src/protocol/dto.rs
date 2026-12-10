use serde::{Deserialize, Serialize};

use crate::settings::ConflictPolicy;

pub const MAIN_QUEUE_ID: &str = "main";
pub const DEFAULT_MAIN_QUEUE_MAX_CONCURRENT: usize = 4;

pub fn default_queue_id() -> String {
    MAIN_QUEUE_ID.to_string()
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueDto {
    #[serde(default = "default_queue_id")]
    pub queue_id: String,
    pub name: String,
    pub max_concurrent: usize,
    pub running: bool,
    #[serde(default)]
    pub schedule: QueueScheduleDto,
    #[serde(default)]
    pub completion_action: QueueCompletionAction,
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
    pub completion_action: TaskCompletionAction,
    #[serde(default)]
    pub created_at: i64,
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
    #[serde(default)]
    pub segments: Vec<SegmentDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NativeHostStatusDto {
    pub browser: String,
    pub installed: bool,
    pub manifest_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthDiagnosticsDto {
    pub daemon_ok: bool,
    pub daemon_version: String,
    pub ws_ok: bool,
    pub ws_url: String,
    pub autostart_enabled: bool,
    pub native_hosts: Vec<NativeHostStatusDto>,
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
    pub ffmpeg_version: Option<String>,
    pub ffmpeg_capability_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaVariantDto {
    pub id: String,
    /// `"video"` | `"audio"` | `"subtitle"`
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub frame_rate: Option<String>,
    #[serde(default)]
    pub bandwidth_bps: u64,
    #[serde(default)]
    pub codecs: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub estimated_bytes: Option<u64>,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaProbeResultDto {
    pub protocol: String,
    pub manifest_url: String,
    pub suggested_title: String,
    #[serde(default)]
    pub duration_secs: Option<f64>,
    #[serde(default)]
    pub video_variants: Vec<MediaVariantDto>,
    #[serde(default)]
    pub audio_tracks: Vec<MediaVariantDto>,
    #[serde(default)]
    pub subtitle_tracks: Vec<MediaVariantDto>,
    #[serde(default)]
    pub is_drm_protected: bool,
    #[serde(default)]
    pub drm_systems: Vec<String>,
    #[serde(default)]
    pub drm_message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaSelectionDto {
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub audio_id: Option<String>,
    #[serde(default)]
    pub subtitle_id: Option<String>,
    #[serde(default)]
    pub audio_only: bool,
}

fn default_site_rule_enabled() -> bool {
    true
}

/// Hot-updatable declarative JSON Site Rule for extracting video titles and Media Streams (ADR-0006).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SiteRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub host_patterns: Vec<String>,
    #[serde(default)]
    pub title_selector: Option<String>,
    #[serde(default)]
    pub response_url_patterns: Vec<String>,
    #[serde(default)]
    pub media_json_paths: Vec<String>,
    #[serde(default)]
    pub media_regexes: Vec<String>,
    #[serde(default = "default_site_rule_enabled")]
    pub enabled: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BatchDownloadItem {
    pub url: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub headers: std::collections::HashMap<String, String>,
}

impl std::fmt::Debug for BatchDownloadItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BatchDownloadItem")
            .field("url", &self.url)
            .field("filename", &self.filename)
            .field("referer", &self.referer)
            .field(
                "cookies",
                &self.cookies.as_deref().map(|c| if c.is_empty() { "" } else { "[REDACTED]" }),
            )
            .field("user_agent", &self.user_agent)
            .field("username", &self.username)
            .field(
                "password",
                &self.password.as_deref().map(|p| if p.is_empty() { "" } else { "[REDACTED]" }),
            )
            .field("description", &self.description)
            .field("headers_count", &self.headers.len())
            .finish()
    }
}
