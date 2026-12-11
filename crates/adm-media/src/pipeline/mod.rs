mod dash_fetch;
pub(crate) mod fetch;
pub mod fragment_store;
pub(crate) mod hls_fetch;
mod tracker;

use adm_core::{format_error_chain, ConflictPolicy, TokenBucketLimiter, TwoTierLimiter};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::broadcast;

use crate::dash::DashError;
use crate::hls::HlsError;
use crate::remux::{RemuxBackend, RemuxError};
use fetch::{build_headers, fetch_text_retry};
pub use fragment_store::{
    default_media_work_dir, media_work_dir_in_temp, FragmentIndex, FragmentStore,
};

#[derive(Debug, Error)]
pub enum MediaPipelineError {
    #[error("HTTP error: {}", format_error_chain(.0))]
    Http(#[from] reqwest::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("HLS error: {0}")]
    Hls(#[from] HlsError),
    #[error("DASH error: {0}")]
    Dash(#[from] DashError),
    #[error("Remux error: {0}")]
    Remux(#[from] RemuxError),
    #[error("Core error: {0}")]
    Core(#[from] adm_core::AdmError),
    #[error("download cancelled")]
    Cancelled,
    #[error("DRM protected media cannot be downloaded: {0}")]
    DrmProtected(String),
    #[error("unsupported media manifest: {0}")]
    Unsupported(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaDownloadOptions {
    pub manifest_url: String,
    pub output_path: PathBuf,
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
    #[serde(default = "default_backend")]
    pub remux_backend: RemuxBackend,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default = "default_segment_retries")]
    pub max_segment_retries: u32,
    #[serde(default)]
    pub work_dir: Option<PathBuf>,
    /// Optional independent temporary directory for `.admmedia` fragments and intermediate `.admpart` remux output.
    #[serde(default)]
    pub temp_dir: Option<PathBuf>,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    #[serde(default)]
    pub ffmpeg_path: Option<PathBuf>,
    /// Optional chosen video variant ID (or HLS variant URL / index).
    #[serde(default)]
    pub selected_video_id: Option<String>,
    /// Optional chosen audio rendition / track ID.
    #[serde(default)]
    pub selected_audio_id: Option<String>,
    /// Optional chosen subtitle track ID.
    #[serde(default)]
    pub selected_subtitle_id: Option<String>,
    /// When true, download audio track only (if present).
    #[serde(default)]
    pub audio_only: bool,
    #[serde(skip)]
    pub global_limiter: Option<TokenBucketLimiter>,
    #[serde(skip)]
    pub task_limiter: Option<TokenBucketLimiter>,
}

impl MediaDownloadOptions {
    pub fn simple(manifest_url: String, output_path: PathBuf) -> Self {
        Self {
            manifest_url,
            output_path,
            concurrency: default_concurrency(),
            remux_backend: default_backend(),
            headers: HashMap::new(),
            max_segment_retries: default_segment_retries(),
            work_dir: None,
            temp_dir: None,
            conflict_policy: ConflictPolicy::default(),
            ffmpeg_path: None,
            selected_video_id: None,
            selected_audio_id: None,
            selected_subtitle_id: None,
            audio_only: false,
            global_limiter: None,
            task_limiter: None,
        }
    }

    pub fn effective_temp_dir(&self) -> Option<&Path> {
        self.temp_dir
            .as_deref()
            .filter(|p| !p.as_os_str().is_empty())
    }

    pub fn effective_work_dir(&self) -> PathBuf {
        self.work_dir.clone().unwrap_or_else(|| {
            media_work_dir_in_temp(&self.output_path, self.effective_temp_dir())
        })
    }

    pub fn effective_part_path(&self) -> PathBuf {
        adm_core::part_path_in_temp(&self.output_path, self.effective_temp_dir())
    }
}

fn default_concurrency() -> usize {
    16
}
fn default_backend() -> RemuxBackend {
    RemuxBackend::Auto
}
fn default_segment_retries() -> u32 {
    4
}

/// Compact per-segment state for live parallel visualization: `0 = pending`, `1 = active`, `2 = completed`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaProgressEvent {
    pub downloaded_segments: usize,
    pub total_segments: usize,
    pub active_workers: usize,
    pub downloaded_bytes: u64,
    pub completed_segment_bytes: u64,
    pub speed_bps: u64,
    pub stage: String,
    pub segment_states: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaDownloadSummary {
    pub protocol: String,
    pub output_path: PathBuf,
    pub segments_downloaded: usize,
    pub remux_backend: String,
    pub output_bytes: u64,
    #[serde(default)]
    pub skipped: bool,
}

pub struct MediaDownloader {
    pub(crate) client: Client,
    global_limiter: Option<TokenBucketLimiter>,
}

impl MediaDownloader {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            global_limiter: None,
        }
    }

    pub fn with_global_limiter(client: Client, global_limiter: TokenBucketLimiter) -> Self {
        Self {
            client,
            global_limiter: Some(global_limiter),
        }
    }

    pub async fn download(
        &self,
        opts: MediaDownloadOptions,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        self.download_with_progress(opts, None, None).await
    }

    pub async fn download_with_progress(
        &self,
        opts: MediaDownloadOptions,
        cancel_flag: Option<Arc<AtomicBool>>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        let headers = build_headers(&opts.headers);
        let manifest_text = fetch_text_retry(
            &self.client,
            &opts.manifest_url,
            &headers,
            opts.max_segment_retries,
        )
        .await?;

        let limiter = TwoTierLimiter::new(
            opts.global_limiter
                .clone()
                .or_else(|| self.global_limiter.clone()),
            opts.task_limiter.clone(),
        );

        let trimmed = manifest_text.trim_start();
        if trimmed.starts_with("#EXTM3U") {
            self.download_hls(
                &manifest_text,
                &opts,
                &headers,
                cancel_flag,
                progress_tx,
                &limiter,
            )
            .await
        } else if trimmed.starts_with('<') && trimmed.contains("<MPD") {
            self.download_dash(
                &manifest_text,
                &opts,
                &headers,
                cancel_flag,
                progress_tx,
                &limiter,
            )
            .await
        } else {
            Err(MediaPipelineError::Unsupported(
                "manifest is neither #EXTM3U (HLS) nor <MPD> (DASH)".into(),
            ))
        }
    }
}
