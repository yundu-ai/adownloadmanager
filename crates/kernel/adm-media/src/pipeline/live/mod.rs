//! Live Recording pipeline for live HLS (no `#EXT-X-ENDLIST`) and dynamic DASH (`type="dynamic"`).
//!
//! Polls live manifests on schedule, persists only unseen incremental Media Fragments into
//! `FragmentStore`, emits real-time `"recording"` progress (`recorded_duration_secs`, `downloaded_bytes`),
//! and immediately remuxes & saves on `stop_and_save()`, safety-cap hit, or stream completion.

mod dash;
mod hls;

use adm_core::finalize_part_file;
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio::time::{Duration, Instant};
use tracing::info;

use crate::remux::{remux_single_stream_with_options, remux_video_audio_with_options};

use super::fragment_store::FragmentStore;
use super::{
    MediaDownloadOptions, MediaDownloadSummary, MediaDownloader, MediaPipelineError,
    MediaProgressEvent, PipelineControl,
};

pub(super) struct LiveMetrics {
    pub(super) recorded_segments: usize,
    pub(super) downloaded_bytes: u64,
    pub(super) recorded_duration_secs: f64,
    last_bytes: u64,
    last_tick: Instant,
}

impl LiveMetrics {
    pub(super) fn new() -> Self {
        Self {
            recorded_segments: 0,
            downloaded_bytes: 0,
            recorded_duration_secs: 0.0,
            last_bytes: 0,
            last_tick: Instant::now(),
        }
    }

    pub(super) fn duration_whole_secs(&self) -> u64 {
        self.recorded_duration_secs.floor().max(0.0) as u64
    }

    pub(super) fn hit_safety_cap(&self, opts: &MediaDownloadOptions) -> bool {
        let byte_cap = opts.live_max_bytes > 0 && self.downloaded_bytes >= opts.live_max_bytes;
        let dur_cap = opts.live_max_duration_secs > 0
            && self.recorded_duration_secs >= opts.live_max_duration_secs as f64;
        byte_cap || dur_cap
    }

    pub(super) fn emit(&mut self, tx: Option<&broadcast::Sender<MediaProgressEvent>>, stage: &str) {
        let Some(tx) = tx else {
            return;
        };
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        let speed_bps = if dt >= 0.05 {
            let delta = self.downloaded_bytes.saturating_sub(self.last_bytes);
            self.last_bytes = self.downloaded_bytes;
            self.last_tick = now;
            (delta as f64 / dt) as u64
        } else {
            0
        };
        let _ = tx.send(MediaProgressEvent {
            downloaded_segments: self.recorded_segments,
            total_segments: 0,
            active_workers: if stage == "recording" { 1 } else { 0 },
            downloaded_bytes: self.downloaded_bytes,
            completed_segment_bytes: self.downloaded_bytes,
            total_bytes_hint: None,
            speed_bps,
            stage: stage.to_string(),
            segment_states: Vec::new(),
            is_live_recording: true,
            recorded_duration_secs: self.duration_whole_secs(),
        });
    }
}

pub(super) fn compute_poll_interval(
    override_ms: Option<u64>,
    hint_secs: f64,
    default_secs: f64,
) -> Duration {
    if let Some(ms) = override_ms {
        return Duration::from_millis(ms.max(10));
    }
    let secs = if hint_secs > 0.0 {
        hint_secs
    } else {
        default_secs
    };
    Duration::from_secs_f64(secs.clamp(0.1, 5.0))
}

pub(super) fn is_stream_ended_http_error(err: &MediaPipelineError) -> bool {
    matches!(
        err,
        MediaPipelineError::Http(e)
            if matches!(e.status().map(|s| s.as_u16()), Some(404 | 410))
    )
}

impl MediaDownloader {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn finalize_live_recording(
        &self,
        protocol: &str,
        store: Arc<FragmentStore>,
        v_keys: Option<Vec<String>>,
        a_keys: Option<Vec<String>>,
        opts: &MediaDownloadOptions,
        pctrl: &PipelineControl,
        metrics: &mut LiveMetrics,
        progress_tx: Option<&broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        if pctrl.is_cancelled() {
            return Err(MediaPipelineError::Cancelled);
        }
        if metrics.recorded_segments == 0 {
            return Err(MediaPipelineError::Unsupported(
                "live recording stopped before capturing any fragments".into(),
            ));
        }

        metrics.emit(progress_tx, "remuxing");
        info!(
            protocol,
            segments = metrics.recorded_segments,
            bytes = metrics.downloaded_bytes,
            duration_secs = metrics.duration_whole_secs(),
            "finalizing live recording"
        );

        let v_raw = store.work_dir().join("live_video.raw");
        let a_raw = store.work_dir().join("live_audio.raw");
        let v_path = match v_keys.filter(|k| !k.is_empty()) {
            Some(keys) => {
                store
                    .concat_fragments_to_file_async(keys, v_raw.clone())
                    .await?;
                Some(v_raw.as_path())
            }
            None => None,
        };
        let a_path = match a_keys.filter(|k| !k.is_empty()) {
            Some(keys) => {
                store
                    .concat_fragments_to_file_async(keys, a_raw.clone())
                    .await?;
                Some(a_raw.as_path())
            }
            None => None,
        };

        let part_path = opts.effective_part_path();
        if let Some(parent) = part_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        let remux_res = match (v_path, a_path) {
            (Some(vp), Some(ap)) => {
                remux_video_audio_with_options(
                    vp,
                    ap,
                    &part_path,
                    opts.remux_backend,
                    opts.ffmpeg_path.as_deref(),
                    &[],
                )
                .await?
            }
            (Some(sp), None) | (None, Some(sp)) => {
                remux_single_stream_with_options(
                    sp,
                    &part_path,
                    opts.remux_backend,
                    opts.ffmpeg_path.as_deref(),
                    &[],
                )
                .await?
            }
            (None, None) => {
                return Err(MediaPipelineError::Unsupported(
                    "no recorded live fragments available to remux".into(),
                ));
            }
        };

        if pctrl.is_cancelled() {
            let _ = std::fs::remove_file(&part_path);
            return Err(MediaPipelineError::Cancelled);
        }

        let finalized = finalize_part_file(&part_path, &opts.output_path, opts.conflict_policy)?;
        if let Ok(owned) = Arc::try_unwrap(store) {
            owned.cleanup();
        } else {
            let _ = std::fs::remove_dir_all(opts.effective_work_dir());
        }

        Ok(MediaDownloadSummary {
            protocol: protocol.to_string(),
            output_path: finalized.final_path,
            segments_downloaded: metrics.recorded_segments,
            remux_backend: remux_res.backend_used,
            output_bytes: remux_res.output_bytes,
            skipped: finalized.skipped,
            is_live_recording: true,
            recorded_duration_secs: metrics.duration_whole_secs(),
        })
    }
}
