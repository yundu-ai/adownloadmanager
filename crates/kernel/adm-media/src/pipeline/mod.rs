mod dash_fetch;
pub(crate) mod fetch;
pub mod fragment_store;
pub(crate) mod hls_fetch;
mod hls_validation;
mod live;
mod paired_fetch;
mod tracker;

use adm_core::{
    format_error_chain, ConflictPolicy, DownloadControl, TokenBucketLimiter, TwoTierLimiter,
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::broadcast;
use tokio::time::Duration;

use crate::dash::DashError;
use crate::hls::HlsError;
use crate::remux::{RemuxBackend, RemuxError};
use fetch::{build_headers, fetch_text_retry};
pub use fragment_store::{
    default_media_work_dir, media_work_dir_in_temp, FragmentIndex, FragmentStore,
};
pub use hls_fetch::detect_hls_drm_method;
pub use tracker::ProgressTracker;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveWaitOutcome {
    Elapsed,
    StopAndSave,
    Cancelled,
}

#[derive(Clone, Default)]
pub(crate) struct PipelineControl {
    pub(crate) cancel_flag: Option<Arc<AtomicBool>>,
    pub(crate) control: Option<DownloadControl>,
}

impl PipelineControl {
    pub(crate) fn from_cancel_flag(cancel_flag: Option<Arc<AtomicBool>>) -> Self {
        Self {
            cancel_flag,
            control: None,
        }
    }

    pub(crate) fn from_control(control: Option<DownloadControl>) -> Self {
        Self {
            cancel_flag: None,
            control,
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancel_flag
            .as_ref()
            .is_some_and(|f| f.load(Ordering::SeqCst))
            || self.control.as_ref().is_some_and(|c| c.is_cancelled())
    }

    pub(crate) fn is_stop_and_save(&self) -> bool {
        self.control
            .as_ref()
            .is_some_and(|c| c.is_stop_and_save())
    }

    pub(crate) async fn wait_live_poll(&self, dur: Duration) -> LiveWaitOutcome {
        if self.is_cancelled() {
            return LiveWaitOutcome::Cancelled;
        }
        if self.is_stop_and_save() {
            return LiveWaitOutcome::StopAndSave;
        }
        if let Some(ref ctrl) = self.control {
            let cancel_fut = ctrl.cancelled_notified();
            let stop_fut = ctrl.stop_and_save_notified();
            tokio::pin!(cancel_fut);
            tokio::pin!(stop_fut);
            // Re-check after registering notified futures to eliminate lost wakeups.
            if self.is_cancelled() {
                return LiveWaitOutcome::Cancelled;
            }
            if self.is_stop_and_save() {
                return LiveWaitOutcome::StopAndSave;
            }
            tokio::select! {
                _ = &mut cancel_fut => LiveWaitOutcome::Cancelled,
                _ = &mut stop_fut => LiveWaitOutcome::StopAndSave,
                _ = tokio::time::sleep(dur) => {
                    if self.is_cancelled() {
                        LiveWaitOutcome::Cancelled
                    } else if self.is_stop_and_save() {
                        LiveWaitOutcome::StopAndSave
                    } else {
                        LiveWaitOutcome::Elapsed
                    }
                }
            }
        } else {
            let step = Duration::from_millis(50);
            let mut remaining = dur;
            while !remaining.is_zero() {
                let slice = remaining.min(step);
                tokio::time::sleep(slice).await;
                if self.is_cancelled() {
                    return LiveWaitOutcome::Cancelled;
                }
                remaining = remaining.saturating_sub(slice);
            }
            LiveWaitOutcome::Elapsed
        }
    }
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
    /// Optional companion audio URL for manifestless split video + audio downloads.
    #[serde(default)]
    pub paired_audio_url: Option<String>,
    /// Optional per-track headers for `paired_audio_url` (inherits `headers` when empty).
    #[serde(default)]
    pub paired_audio_headers: HashMap<String, String>,
    /// Live Recording safety cap in seconds (`0` disables duration cap).
    #[serde(default)]
    pub live_max_duration_secs: u64,
    /// Live Recording safety cap in bytes (`0` disables size cap).
    #[serde(default)]
    pub live_max_bytes: u64,
    /// Optional override for Live Recording manifest polling interval in milliseconds.
    #[serde(default)]
    pub live_poll_interval_override_ms: Option<u64>,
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
            paired_audio_url: None,
            paired_audio_headers: HashMap::new(),
            live_max_duration_secs: 0,
            live_max_bytes: 0,
            live_poll_interval_override_ms: None,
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
    #[serde(default)]
    pub total_bytes_hint: Option<u64>,
    pub speed_bps: u64,
    pub stage: String,
    pub segment_states: Vec<u8>,
    #[serde(default)]
    pub is_live_recording: bool,
    #[serde(default)]
    pub recorded_duration_secs: u64,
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
    #[serde(default)]
    pub is_live_recording: bool,
    #[serde(default)]
    pub recorded_duration_secs: u64,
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
        self.download_inner(opts, PipelineControl::default(), None)
            .await
    }

    pub async fn download_with_progress(
        &self,
        opts: MediaDownloadOptions,
        cancel_flag: Option<Arc<AtomicBool>>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        self.download_inner(opts, PipelineControl::from_cancel_flag(cancel_flag), progress_tx)
            .await
    }

    pub async fn download_with_control(
        &self,
        opts: MediaDownloadOptions,
        control: Option<DownloadControl>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        self.download_inner(opts, PipelineControl::from_control(control), progress_tx)
            .await
    }

    async fn download_inner(
        &self,
        opts: MediaDownloadOptions,
        pctrl: PipelineControl,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        if pctrl.is_cancelled() {
            return Err(MediaPipelineError::Cancelled);
        }
        let limiter = if let Some(ctrl) = pctrl.control.as_ref() {
            ctrl.two_tier_limiter()
        } else {
            TwoTierLimiter::new(
                opts.global_limiter
                    .clone()
                    .or_else(|| self.global_limiter.clone()),
                opts.task_limiter.clone(),
            )
        };

        if let Some(audio_url) = opts
            .paired_audio_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return self
                .download_paired_streams(audio_url, &opts, &pctrl, progress_tx)
                .await;
        }

        let headers = build_headers(&opts.headers);
        let manifest_text = fetch_text_retry(
            &self.client,
            &opts.manifest_url,
            &headers,
            opts.max_segment_retries,
        )
        .await?;

        let trimmed = manifest_text.trim_start();
        if trimmed.starts_with("#EXTM3U") {
            self.download_hls(&manifest_text, &opts, &headers, &pctrl, progress_tx, &limiter)
                .await
        } else if trimmed.starts_with('<') && trimmed.contains("<MPD") {
            self.download_dash(&manifest_text, &opts, &headers, &pctrl, progress_tx, &limiter)
                .await
        } else {
            Err(MediaPipelineError::Unsupported(
                "manifest is neither #EXTM3U (HLS) nor <MPD> (DASH)".into(),
            ))
        }
    }
}
