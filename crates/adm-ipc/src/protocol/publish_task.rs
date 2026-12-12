use serde::{Deserialize, Serialize};

use super::publish::{PublishAdapterKind, PublishPlatform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishContentKind {
    #[default]
    Video,
    TextDynamic,
}

impl PublishContentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::TextDynamic => "text_dynamic",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "text_dynamic" => Self::TextDynamic,
            _ => Self::Video,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishTaskStatus {
    #[default]
    Draft,
    Queued,
    Uploading,
    PendingManual,
    Published,
    Failed,
}

impl PublishTaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Queued => "queued",
            Self::Uploading => "uploading",
            Self::PendingManual => "pending_manual",
            Self::Published => "published",
            Self::Failed => "failed",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "queued" => Self::Queued,
            "uploading" => Self::Uploading,
            "pending_manual" => Self::PendingManual,
            "published" => Self::Published,
            "failed" => Self::Failed,
            _ => Self::Draft,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BilibiliPublishMetadata {
    /// Bilibili partition ID (`tid`, e.g., `17` Gaming, `188` Tech).
    pub tid: u32,
    pub tags: Vec<String>,
    pub description: String,
    /// `1` = original (自制), `2` = reprint (转载).
    pub copyright: u8,
    pub source_url: Option<String>,
    /// Optional scheduled publish UNIX timestamp (`dtime`).
    pub dtime: Option<i64>,
    /// Optional `biliup` upload line (`bda2`, `ws`, `qn`, `tx`, `alia`).
    pub upload_line: Option<String>,
    pub dynamic_text: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DouyinPublishMetadata {
    pub hashtags: Vec<String>,
    pub description: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PublishTaskMetadata {
    pub bilibili: Option<BilibiliPublishMetadata>,
    pub douyin: Option<DouyinPublishMetadata>,
    pub text_dynamic: Option<String>,
    pub has_subtitle_notice: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishTaskTargetDraft {
    pub platform: PublishPlatform,
    pub account_id: String,
    #[serde(default)]
    pub adapter_override: Option<PublishAdapterKind>,
    #[serde(default)]
    pub metadata: Option<PublishTaskMetadata>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SubmitPublishDraftRequest {
    pub targets: Vec<PublishTaskTargetDraft>,
    pub content_kind: PublishContentKind,
    pub source_task_id: Option<String>,
    pub media_files: Vec<String>,
    pub cover_path: Option<String>,
    pub title: String,
    pub default_metadata: PublishTaskMetadata,
    /// Must be `true` to confirm and start execution; `false` saves unconfirmed `Draft` tasks.
    pub confirm_start: bool,
}

/// Persisted Publish Task state tracking independent per-platform / per-account upload or handoff.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishTaskDto {
    pub id: String,
    pub platform: PublishPlatform,
    pub account_id: String,
    #[serde(default)]
    pub account_alias: String,
    pub adapter_kind: PublishAdapterKind,
    pub content_kind: PublishContentKind,
    #[serde(default)]
    pub source_task_id: Option<String>,
    #[serde(default)]
    pub media_files: Vec<String>,
    #[serde(default)]
    pub cover_path: Option<String>,
    pub title: String,
    #[serde(default)]
    pub metadata: PublishTaskMetadata,
    pub status: PublishTaskStatus,
    #[serde(default)]
    pub progress_percent: u8,
    #[serde(default)]
    pub uploaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub remote_id: Option<String>,
    #[serde(default)]
    pub remote_url: Option<String>,
    #[serde(default)]
    pub error_message: Option<String>,
    #[serde(default)]
    pub logs_tail: String,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub published_at: Option<i64>,
}

/// Broadcast when a video Download Task with `open_publish_draft_on_complete` finishes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishDraftPromptEvent {
    pub source_task_id: String,
    pub video_path: String,
    pub suggested_title: String,
    #[serde(default)]
    pub source_url: Option<String>,
    pub has_companion_subtitles: bool,
    #[serde(default)]
    pub subtitle_lossless_notice: Option<String>,
}

/// Mark a `PendingManual` Douyin Publish Task as published (optionally linking latest item via CLI).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CompleteManualPublishRequest {
    pub publish_task_id: String,
    pub remote_id: Option<String>,
    pub remote_url: Option<String>,
    pub match_latest_via_cli: bool,
}
