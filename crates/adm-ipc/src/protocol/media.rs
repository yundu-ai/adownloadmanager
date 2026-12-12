use super::subtitle::{SubtitleAttachmentsConfigDto, SubtitleProtocolKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemuxBackendPreference {
    #[default]
    Auto,
    Native,
    Ffmpeg,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NativeHostStatusDto {
    pub browser: String,
    pub installed: bool,
    pub manifest_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AntivirusPresetDto {
    pub id: String,
    pub name: String,
    pub executable_path: String,
    pub args_template: String,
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
    #[serde(default)]
    pub antivirus_presets: Vec<AntivirusPresetDto>,
    #[serde(default)]
    pub wake_timer_note: Option<String>,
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
    pub is_live: bool,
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

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaSelectionDto {
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub audio_id: Option<String>,
    #[serde(default)]
    pub subtitle_id: Option<String>,
    #[serde(default)]
    pub audio_only: bool,
    #[serde(default)]
    pub subtitle_attachments: Option<SubtitleAttachmentsConfigDto>,
    /// Optional companion audio stream URL for manifestless split video+audio streams
    /// (Douyin, Bilibili m4s, YouTube videoplayback, Reddit DASH, or generic MSE sites).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_url: Option<String>,
    /// Optional per-track headers for fetching `audio_url` (inherits main headers when empty).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub audio_headers: HashMap<String, String>,
}

impl fmt::Debug for MediaSelectionDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MediaSelectionDto")
            .field("video_id", &self.video_id)
            .field("audio_id", &self.audio_id)
            .field("subtitle_id", &self.subtitle_id)
            .field("audio_only", &self.audio_only)
            .field("subtitle_attachments", &self.subtitle_attachments)
            .field("audio_url", &self.audio_url)
            .field("audio_headers_count", &self.audio_headers.len())
            .finish()
    }
}

fn default_site_rule_enabled() -> bool {
    true
}

/// Hot-updatable declarative JSON Site Rule for extracting video titles, Media Streams, and Subtitle Tracks (ADR-0006, ADR-0010).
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
    #[serde(default)]
    pub subtitle_url_patterns: Vec<String>,
    #[serde(default)]
    pub subtitle_json_paths: Vec<String>,
    #[serde(default)]
    pub subtitle_regexes: Vec<String>,
    #[serde(default)]
    pub subtitle_protocol: SubtitleProtocolKind,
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
    pub headers: HashMap<String, String>,
}

impl fmt::Debug for BatchDownloadItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BatchDownloadItem")
            .field("url", &self.url)
            .field("filename", &self.filename)
            .field("referer", &self.referer)
            .field(
                "cookies",
                &self
                    .cookies
                    .as_deref()
                    .map(|c| if c.is_empty() { "" } else { "[REDACTED]" }),
            )
            .field("user_agent", &self.user_agent)
            .field("username", &self.username)
            .field(
                "password",
                &self
                    .password
                    .as_deref()
                    .map(|p| if p.is_empty() { "" } else { "[REDACTED]" }),
            )
            .field("description", &self.description)
            .field("headers_count", &self.headers.len())
            .finish()
    }
}
