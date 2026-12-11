use adm_ipc::{ConflictPolicy, TaskCompletionAction};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::manager::spawn::FileDownloadParams;
use crate::manager::spawn_media::MediaDownloadParams;
use crate::manager::title::is_media_manifest_url;

pub enum PendingDuplicatePayload {
    File(FileDownloadParams),
    Media(MediaDownloadParams),
}

impl PendingDuplicatePayload {
    pub fn url(&self) -> &str {
        match self {
            Self::File(p) => &p.url,
            Self::Media(p) => &p.manifest_url,
        }
    }

    pub fn task_kind(&self) -> &'static str {
        match self {
            Self::Media(_) => "media",
            Self::File(p) if is_media_manifest_url(&p.url) => "media",
            Self::File(_) => "file",
        }
    }

    pub fn headers(&self) -> &HashMap<String, String> {
        match self {
            Self::File(p) => &p.headers,
            Self::Media(p) => &p.headers,
        }
    }

    pub fn proxy_override(&self) -> Option<&String> {
        match self {
            Self::File(p) => p.proxy_override.as_ref(),
            Self::Media(p) => p.proxy_override.as_ref(),
        }
    }

    pub fn dir_overrides(&self) -> (Option<String>, Option<PathBuf>) {
        match self {
            Self::File(p) => (p.category_override.clone(), p.save_dir_override.clone()),
            Self::Media(p) => (p.category_override.clone(), p.save_dir_override.clone()),
        }
    }
}

pub struct PendingDuplicate {
    pub pending_id: String,
    pub existing_task_id: String,
    pub suggested_filename: String,
    pub from_offer: bool,
    pub browser_download_id: Option<i64>,
    pub payload: PendingDuplicatePayload,
    pub created_at: i64,
}

pub struct DirectDownloadInput {
    pub url: String,
    pub filename: Option<String>,
    pub headers: HashMap<String, String>,
    pub max_connections: Option<usize>,
    pub speed_limit_bps: Option<u64>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub method: Option<String>,
    pub post_body_b64: Option<String>,
    pub expected_checksum: Option<String>,
    pub proxy_override: Option<String>,
    pub save_dir: Option<String>,
    pub queue_id: Option<String>,
    pub start_now: Option<bool>,
    pub completion_action: Option<TaskCompletionAction>,
}

pub(super) struct ExistingTaskMatch {
    pub task_id: String,
    pub filename: String,
    pub status: String,
    pub output_path: String,
}
