//! Manifestless paired video + audio split-stream downloader and lossless remux pipeline.
//!
//! Handles adaptive MSE / Range-based platforms (Douyin/TikTok, Bilibili `.m4s`, YouTube
//! `videoplayback`, Reddit DASH, Vimeo, and generic split streams) where video and audio
//! tracks are fetched as separate HTTP resources without an `.m3u8` or `.mpd` manifest.

use adm_core::{
    finalize_part_file, DownloadControl, DownloadEngine, DownloadRequest, ProgressEvent,
    TokenBucketLimiter,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;

use crate::mp4_mux::inspect_mp4_tracks;
use crate::remux::{remux_single_stream_with_options, remux_video_audio_with_options, RemuxError};

use super::{
    MediaDownloadOptions, MediaDownloadSummary, MediaDownloader, MediaPipelineError,
    MediaProgressEvent, PipelineControl,
};

struct DualProgressState {
    v_down: AtomicU64,
    v_total: AtomicU64,
    v_speed: AtomicU64,
    v_workers: AtomicUsize,
    v_done: AtomicBool,
    a_down: AtomicU64,
    a_total: AtomicU64,
    a_speed: AtomicU64,
    a_workers: AtomicUsize,
    a_done: AtomicBool,
}

impl DualProgressState {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            v_down: AtomicU64::new(0),
            v_total: AtomicU64::new(0),
            v_speed: AtomicU64::new(0),
            v_workers: AtomicUsize::new(0),
            v_done: AtomicBool::new(false),
            a_down: AtomicU64::new(0),
            a_total: AtomicU64::new(0),
            a_speed: AtomicU64::new(0),
            a_workers: AtomicUsize::new(0),
            a_done: AtomicBool::new(false),
        })
    }

    fn snapshot(&self, stage: String) -> MediaProgressEvent {
        let vd = self.v_down.load(Ordering::Relaxed);
        let ad = self.a_down.load(Ordering::Relaxed);
        let vt = self.v_total.load(Ordering::Relaxed);
        let at = self.a_total.load(Ordering::Relaxed);
        let total_hint = (vt > 0 && at > 0).then(|| (vt + at).max(vd + ad));
        let done_segs =
            usize::from(self.v_done.load(Ordering::Relaxed)) + usize::from(self.a_done.load(Ordering::Relaxed));
        let v_st = if self.v_done.load(Ordering::Relaxed) { 2 } else { 1 };
        let a_st = if self.a_done.load(Ordering::Relaxed) { 2 } else { 1 };
        MediaProgressEvent {
            downloaded_segments: done_segs,
            total_segments: 2,
            active_workers: self.v_workers.load(Ordering::Relaxed)
                + self.a_workers.load(Ordering::Relaxed),
            downloaded_bytes: vd.saturating_add(ad),
            completed_segment_bytes: vd.saturating_add(ad),
            total_bytes_hint: total_hint,
            speed_bps: self
                .v_speed
                .load(Ordering::Relaxed)
                .saturating_add(self.a_speed.load(Ordering::Relaxed)),
            stage,
            segment_states: vec![v_st, a_st],
            is_live_recording: false,
            recorded_duration_secs: 0,
        }
    }
}

fn merge_audio_headers(
    base: &HashMap<String, String>,
    overrides: &HashMap<String, String>,
) -> HashMap<String, String> {
    let mut merged = base.clone();
    for (k, v) in overrides {
        if let Some(existing_key) = merged
            .keys()
            .find(|ek| ek.eq_ignore_ascii_case(k))
            .cloned()
        {
            merged.remove(&existing_key);
        }
        merged.insert(k.clone(), v.clone());
    }
    merged
}

fn spawn_progress_bridge(
    mut rx: broadcast::Receiver<ProgressEvent>,
    shared: Arc<DualProgressState>,
    is_video: bool,
    out_tx: Option<broadcast::Sender<MediaProgressEvent>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            if is_video {
                shared.v_down.store(ev.downloaded_bytes, Ordering::Relaxed);
                if let Some(t) = ev.total_bytes {
                    shared.v_total.store(t, Ordering::Relaxed);
                }
                shared.v_speed.store(ev.speed_bps, Ordering::Relaxed);
                shared.v_workers.store(ev.active_workers, Ordering::Relaxed);
            } else {
                shared.a_down.store(ev.downloaded_bytes, Ordering::Relaxed);
                if let Some(t) = ev.total_bytes {
                    shared.a_total.store(t, Ordering::Relaxed);
                }
                shared.a_speed.store(ev.speed_bps, Ordering::Relaxed);
                shared.a_workers.store(ev.active_workers, Ordering::Relaxed);
            }
            if let Some(tx) = &out_tx {
                let _ = tx.send(shared.snapshot("downloading video + audio".into()));
            }
        }
    })
}

async fn build_track_control(
    pctrl: &PipelineControl,
    global_limiter: Option<TokenBucketLimiter>,
    task_limiter: Option<&TokenBucketLimiter>,
) -> DownloadControl {
    if let Some(ref ctrl) = pctrl.control {
        return ctrl.clone();
    }
    let task_rate = match task_limiter {
        Some(lim) => lim.rate_bps().await,
        None => None,
    };
    let ctrl = DownloadControl::with_global_limiter(global_limiter, task_rate);
    if let Some(ref flag) = pctrl.cancel_flag {
        if flag.load(Ordering::SeqCst) {
            ctrl.cancel();
        }
    }
    ctrl
}

fn is_completed_temp_file(path: &Path) -> bool {
    let part = adm_core::part_path_for(path);
    !part.exists()
        && std::fs::metadata(path)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
}

impl MediaDownloader {
    pub(crate) async fn download_paired_streams(
        &self,
        audio_url: &str,
        opts: &MediaDownloadOptions,
        pctrl: &PipelineControl,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        if pctrl.is_cancelled() {
            return Err(MediaPipelineError::Cancelled);
        }

        let work_dir = opts.effective_work_dir();
        std::fs::create_dir_all(&work_dir)?;

        let video_path = work_dir.join("video_stream.bin");
        let audio_path = work_dir.join("audio_stream.bin");

        let engine = DownloadEngine::with_client(self.client.clone());
        let global_lim = opts
            .global_limiter
            .clone()
            .or_else(|| self.global_limiter.clone());
        let control = build_track_control(pctrl, global_lim, opts.task_limiter.as_ref()).await;
        let shared_prog = DualProgressState::new();

        // Forward cancel_flag polling into DownloadControl when caller uses legacy cancel_flag.
        let cancel_forwarder = pctrl.cancel_flag.as_ref().map(|flag| {
            let flag = flag.clone();
            let ctrl = control.clone();
            tokio::spawn(async move {
                while !ctrl.is_cancelled() {
                    if flag.load(Ordering::SeqCst) {
                        ctrl.cancel();
                        break;
                    }
                    tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
                }
            })
        });

        let video_conns = opts.concurrency.clamp(1, 16);
        let audio_conns = (opts.concurrency / 2).clamp(1, 4);
        let audio_headers = merge_audio_headers(&opts.headers, &opts.paired_audio_headers);

        let (v_tx, v_rx) = broadcast::channel::<ProgressEvent>(32);
        let (a_tx, a_rx) = broadcast::channel::<ProgressEvent>(32);
        let v_bridge = spawn_progress_bridge(v_rx, shared_prog.clone(), true, progress_tx.clone());
        let a_bridge = spawn_progress_bridge(a_rx, shared_prog.clone(), false, progress_tx.clone());

        let v_fut = async {
            if is_completed_temp_file(&video_path) {
                let len = std::fs::metadata(&video_path)?.len();
                shared_prog.v_down.store(len, Ordering::Relaxed);
                shared_prog.v_total.store(len, Ordering::Relaxed);
                shared_prog.v_done.store(true, Ordering::Relaxed);
                return Ok::<(), MediaPipelineError>(());
            }
            let mut req = DownloadRequest::new(opts.manifest_url.clone(), video_path.clone());
            req.headers = opts.headers.clone();
            req.max_connections = video_conns;
            req.max_retries = opts.max_segment_retries.max(3);
            req.resume = true;
            req.conflict_policy = adm_core::ConflictPolicy::Overwrite;
            let sum = engine.download(req, control.clone(), Some(v_tx)).await?;
            shared_prog.v_down.store(sum.total_bytes, Ordering::Relaxed);
            shared_prog.v_total.store(sum.total_bytes, Ordering::Relaxed);
            shared_prog.v_workers.store(0, Ordering::Relaxed);
            shared_prog.v_done.store(true, Ordering::Relaxed);
            Ok(())
        };

        let a_fut = async {
            if is_completed_temp_file(&audio_path) {
                let len = std::fs::metadata(&audio_path)?.len();
                shared_prog.a_down.store(len, Ordering::Relaxed);
                shared_prog.a_total.store(len, Ordering::Relaxed);
                shared_prog.a_done.store(true, Ordering::Relaxed);
                return Ok::<(), MediaPipelineError>(());
            }
            let mut req = DownloadRequest::new(audio_url.to_string(), audio_path.clone());
            req.headers = audio_headers;
            req.max_connections = audio_conns;
            req.max_retries = opts.max_segment_retries.max(3);
            req.resume = true;
            req.conflict_policy = adm_core::ConflictPolicy::Overwrite;
            let sum = engine.download(req, control.clone(), Some(a_tx)).await?;
            shared_prog.a_down.store(sum.total_bytes, Ordering::Relaxed);
            shared_prog.a_total.store(sum.total_bytes, Ordering::Relaxed);
            shared_prog.a_workers.store(0, Ordering::Relaxed);
            shared_prog.a_done.store(true, Ordering::Relaxed);
            Ok(())
        };

        let dl_res = tokio::try_join!(v_fut, a_fut);
        v_bridge.abort();
        a_bridge.abort();
        if let Some(h) = cancel_forwarder {
            h.abort();
        }
        if pctrl.is_cancelled() {
            return Err(MediaPipelineError::Cancelled);
        }
        dl_res?;

        if let Some(tx) = &progress_tx {
            let _ = tx.send(shared_prog.snapshot("remuxing".into()));
        }

        let part_path = opts.effective_part_path();
        if let Some(parent) = part_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        // Zero-false-positive guard: if the primary video file already contains both video and audio
        // tracks (e.g., an unrelated page audio stream was heuristically paired), deliver it intact.
        let video_already_has_audio = inspect_mp4_tracks(&video_path)
            .map(|s| s.has_video && s.has_audio)
            .unwrap_or(false);

        let remux_res = if video_already_has_audio {
            remux_single_stream_with_options(
                &video_path,
                &part_path,
                opts.remux_backend,
                opts.ffmpeg_path.as_deref(),
                &[],
            )
            .await?
        } else {
            remux_video_audio_with_options(
                &video_path,
                &audio_path,
                &part_path,
                opts.remux_backend,
                opts.ffmpeg_path.as_deref(),
                &[],
            )
            .await
            .map_err(|err| match err {
                RemuxError::Ffmpeg(msg) if msg.contains("failed to spawn ffmpeg") => {
                    MediaPipelineError::Remux(RemuxError::Ffmpeg(format!(
                        "non-MP4 split stream remux requires FFmpeg (install FFmpeg or configure its path in Settings, or choose an MP4/H.264 stream for built-in pure-Rust remux): {msg}"
                    )))
                }
                other => MediaPipelineError::Remux(other),
            })?
        };

        let finalized = finalize_part_file(&part_path, &opts.output_path, opts.conflict_policy)?;
        let _ = std::fs::remove_dir_all(&work_dir);

        Ok(MediaDownloadSummary {
            protocol: "PAIRED".to_string(),
            output_path: finalized.final_path,
            segments_downloaded: if video_already_has_audio { 1 } else { 2 },
            remux_backend: remux_res.backend_used,
            output_bytes: remux_res.output_bytes,
            skipped: finalized.skipped,
            is_live_recording: false,
            recorded_duration_secs: 0,
        })
    }
}
