use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Request sent to a `transfer_executor` plugin to inspect whether it handles a URL/protocol.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginTransferCanHandleRequestDto {
    pub url: String,
    pub host: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
}

/// Response from a `transfer_executor` plugin capability probe.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginTransferCanHandleResponseDto {
    pub can_handle: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Request sent to a `transfer_executor` plugin to perform a managed download/transfer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginTransferExecuteRequestDto {
    pub task_id: String,
    pub url: String,
    pub output_path: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_selector: Option<String>,
    #[serde(default)]
    pub audio_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<serde_json::Value>,
}

/// Streaming progress update emitted by a `transfer_executor` plugin (e.g. via `$/progress`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginTransferProgressDto {
    pub task_id: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub speed_bps: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Completion result returned by a `transfer_executor` plugin.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginTransferExecuteResponseDto {
    pub output_path: String,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executor_plugin_id: Option<String>,
}

/// Request sent to a `subtitle_provider` plugin to extract subtitles for a page URL.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginSubtitleFetchRequestDto {
    pub page_url: String,
    pub host: String,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_format: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
}

/// Single subtitle track returned by a `subtitle_provider` plugin.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginSubtitleTrackPayloadDto {
    pub language: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default)]
    pub is_auto_generated: bool,
}

/// Result returned by a `subtitle_provider` plugin.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginSubtitleFetchResponseDto {
    #[serde(default)]
    pub tracks: Vec<PluginSubtitleTrackPayloadDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_name: Option<String>,
}

/// Trust tier classification for plugin governance & supply chain verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PluginTrustTier {
    Builtin,
    Official,
    VerifiedCommunity,
    #[default]
    Unverified,
}
