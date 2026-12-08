mod fetch;

use adm_core::format_error_chain;
use reqwest::header::HeaderMap;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::{broadcast, Semaphore};
use tokio::time::{Duration, Instant};
use tracing::info;

use crate::dash::{parse_mpd, DashError};
use crate::hls::{decrypt_aes128_cbc, parse_m3u8, HlsError, HlsMediaPlaylist, HlsPlaylist};
use crate::remux::{remux_single_stream, remux_video_audio, RemuxBackend, RemuxError};
use fetch::{build_headers, fetch_bytes_retry, fetch_text_retry, make_temp_work_dir};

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
    #[error("download cancelled")]
    Cancelled,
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
}

struct AbortOnDrop<T>(Vec<tokio::task::JoinHandle<T>>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        for h in &self.0 {
            h.abort();
        }
    }
}

struct ProgressTracker {
    total_segments: usize,
    done_segments: AtomicUsize,
    active_workers: AtomicUsize,
    live_bytes: Arc<AtomicU64>,
    completed_bytes: AtomicU64,
    states: Vec<AtomicU8>, // 0=pending, 1=active, 2=completed
    stop_flag: AtomicBool,
}

impl ProgressTracker {
    fn new(total_segments: usize) -> Arc<Self> {
        let states = (0..total_segments).map(|_| AtomicU8::new(0)).collect();
        Arc::new(Self {
            total_segments,
            done_segments: AtomicUsize::new(0),
            active_workers: AtomicUsize::new(0),
            live_bytes: Arc::new(AtomicU64::new(0)),
            completed_bytes: AtomicU64::new(0),
            states,
            stop_flag: AtomicBool::new(false),
        })
    }

    fn mark_active(&self, idx: usize) {
        self.active_workers.fetch_add(1, Ordering::Relaxed);
        if let Some(slot) = self.states.get(idx) {
            slot.store(1, Ordering::Relaxed);
        }
    }

    fn mark_done(&self, idx: usize, segment_bytes: u64) {
        self.active_workers.fetch_sub(1, Ordering::Relaxed);
        self.done_segments.fetch_add(1, Ordering::Relaxed);
        self.completed_bytes
            .fetch_add(segment_bytes, Ordering::Relaxed);
        if let Some(slot) = self.states.get(idx) {
            slot.store(2, Ordering::Relaxed);
        }
    }

    fn mark_failed(&self, idx: usize) {
        self.active_workers.fetch_sub(1, Ordering::Relaxed);
        if let Some(slot) = self.states.get(idx) {
            slot.store(0, Ordering::Relaxed);
        }
    }

    fn snapshot(&self, speed_bps: u64, stage: String) -> MediaProgressEvent {
        MediaProgressEvent {
            downloaded_segments: self.done_segments.load(Ordering::Relaxed),
            total_segments: self.total_segments,
            active_workers: self.active_workers.load(Ordering::Relaxed),
            downloaded_bytes: self.live_bytes.load(Ordering::Relaxed),
            completed_segment_bytes: self.completed_bytes.load(Ordering::Relaxed),
            speed_bps,
            stage,
            segment_states: self.states.iter().map(|a| a.load(Ordering::Relaxed)).collect(),
        }
    }

    fn spawn_ticker(
        self: &Arc<Self>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> tokio::task::JoinHandle<()> {
        let tracker = self.clone();
        tokio::spawn(async move {
            let mut last_bytes = 0u64;
            let mut last_tick = Instant::now();
            while !tracker.stop_flag.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(250)).await;
                if let Some(tx) = &progress_tx {
                    let now = Instant::now();
                    let dt = now.duration_since(last_tick).as_secs_f64().max(0.05);
                    let cur = tracker.live_bytes.load(Ordering::Relaxed);
                    let speed = (cur.saturating_sub(last_bytes) as f64 / dt) as u64;
                    last_bytes = cur;
                    last_tick = now;
                    let done = tracker.done_segments.load(Ordering::Relaxed);
                    let total = tracker.total_segments;
                    let _ = tx.send(tracker.snapshot(
                        speed,
                        format!("downloading ({done}/{total} segs)"),
                    ));
                }
            }
        })
    }
}

pub struct MediaDownloader {
    client: Client,
}

impl MediaDownloader {
    pub fn new(client: Client) -> Self {
        Self { client }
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
        let manifest_text =
            fetch_text_retry(&self.client, &opts.manifest_url, &headers, opts.max_segment_retries)
                .await?;

        let trimmed = manifest_text.trim_start();
        if trimmed.starts_with("#EXTM3U") {
            self.download_hls(&manifest_text, &opts, &headers, cancel_flag, progress_tx)
                .await
        } else if trimmed.starts_with('<') && trimmed.contains("<MPD") {
            self.download_dash(&manifest_text, &opts, &headers, cancel_flag, progress_tx)
                .await
        } else {
            Err(MediaPipelineError::Unsupported(
                "manifest is neither #EXTM3U (HLS) nor <MPD> (DASH)".into(),
            ))
        }
    }

    async fn download_hls(
        &self,
        text: &str,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        cancel_flag: Option<Arc<AtomicBool>>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        let parsed = parse_m3u8(text, &opts.manifest_url)?;
        let (video_pl, audio_pl) = match parsed {
            HlsPlaylist::Media(pl) => (pl, None),
            HlsPlaylist::Master(master) => {
                let best = master.variants.first().ok_or_else(|| {
                    MediaPipelineError::Unsupported("master playlist has no variants".into())
                })?;
                info!(url = %best.url, bw = best.bandwidth, "selected best HLS variant");
                let v_text =
                    fetch_text_retry(&self.client, &best.url, headers, opts.max_segment_retries)
                        .await?;
                let HlsPlaylist::Media(v_pl) = parse_m3u8(&v_text, &best.url)? else {
                    return Err(MediaPipelineError::Unsupported(
                        "variant URL did not resolve to a media playlist".into(),
                    ));
                };
                let a_pl = if let Some(group) = &best.audio_group {
                    if let Some(rend) = master
                        .audio_renditions
                        .iter()
                        .find(|r| &r.group_id == group && r.url.is_some())
                    {
                        let a_url = rend.url.as_ref().unwrap();
                        let a_text =
                            fetch_text_retry(&self.client, a_url, headers, opts.max_segment_retries)
                                .await?;
                        match parse_m3u8(&a_text, a_url)? {
                            HlsPlaylist::Media(pl) => Some(pl),
                            _ => None,
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                (v_pl, a_pl)
            }
        };

        let work_dir = make_temp_work_dir(&opts.output_path)?;
        let total_planned = video_pl.segments.len()
            + audio_pl.as_ref().map(|a| a.segments.len()).unwrap_or(0);
        let tracker = ProgressTracker::new(total_planned);
        let ticker = tracker.spawn_ticker(progress_tx.clone());

        let v_raw = work_dir.join("video.raw");
        let v_res = self
            .fetch_hls_media_to_file(&video_pl, &v_raw, opts, headers, cancel_flag.clone(), &tracker, 0)
            .await;

        let res = match v_res {
            Ok(mut total_segs) => {
                let a_raw = if let Some(a_pl) = audio_pl {
                    let p = work_dir.join("audio.raw");
                    total_segs += self
                        .fetch_hls_media_to_file(
                            &a_pl,
                            &p,
                            opts,
                            headers,
                            cancel_flag,
                            &tracker,
                            video_pl.segments.len(),
                        )
                        .await?;
                    Some(p)
                } else {
                    None
                };

                tracker.stop_flag.store(true, Ordering::Relaxed);
                let _ = ticker.await;
                if let Some(tx) = &progress_tx {
                    let _ = tx.send(tracker.snapshot(0, "remuxing".into()));
                }

                let remux_res = if let Some(a_path) = a_raw {
                    remux_video_audio(&v_raw, &a_path, &opts.output_path, opts.remux_backend).await?
                } else {
                    remux_single_stream(&v_raw, &opts.output_path, opts.remux_backend).await?
                };
                Ok(MediaDownloadSummary {
                    protocol: "HLS".to_string(),
                    output_path: opts.output_path.clone(),
                    segments_downloaded: total_segs,
                    remux_backend: remux_res.backend_used,
                    output_bytes: remux_res.output_bytes,
                })
            }
            Err(e) => {
                tracker.stop_flag.store(true, Ordering::Relaxed);
                let _ = ticker.await;
                Err(e)
            }
        };

        let _ = std::fs::remove_dir_all(&work_dir);
        res
    }

    #[allow(clippy::too_many_arguments)]
    async fn fetch_hls_media_to_file(
        &self,
        pl: &HlsMediaPlaylist,
        dest: &Path,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        cancel_flag: Option<Arc<AtomicBool>>,
        tracker: &Arc<ProgressTracker>,
        base_index: usize,
    ) -> Result<usize, MediaPipelineError> {
        let mut init_bytes = Vec::new();
        if let Some(map_url) = &pl.init_map_url {
            init_bytes = fetch_bytes_retry(
                &self.client,
                map_url,
                headers,
                None,
                opts.max_segment_retries,
                Some(&tracker.live_bytes),
                cancel_flag.as_ref(),
            )
            .await?;
        }

        let mut key_cache: HashMap<String, [u8; 16]> = HashMap::new();
        for seg in &pl.segments {
            if let Some(k) = &seg.key {
                if k.method.eq_ignore_ascii_case("AES-128") && !key_cache.contains_key(&k.uri) {
                    let raw = fetch_bytes_retry(
                        &self.client,
                        &k.uri,
                        headers,
                        None,
                        opts.max_segment_retries,
                        None,
                        cancel_flag.as_ref(),
                    )
                    .await?;
                    if raw.len() != 16 {
                        return Err(HlsError::Decrypt(format!(
                            "expected 16-byte AES-128 key, got {}",
                            raw.len()
                        ))
                        .into());
                    }
                    let mut arr = [0u8; 16];
                    arr.copy_from_slice(&raw);
                    key_cache.insert(k.uri.clone(), arr);
                }
            }
        }

        let key_cache = Arc::new(key_cache);
        let sem = Arc::new(Semaphore::new(opts.concurrency.max(1)));
        let mut tasks = AbortOnDrop(Vec::with_capacity(pl.segments.len()));

        for (i, seg) in pl.segments.iter().cloned().enumerate() {
            if cancel_flag.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                return Err(MediaPipelineError::Cancelled);
            }
            let permit = sem.clone().acquire_owned().await.unwrap();
            if cancel_flag.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                return Err(MediaPipelineError::Cancelled);
            }
            let client = self.client.clone();
            let keys = key_cache.clone();
            let hdrs = headers.clone();
            let retries = opts.max_segment_retries;
            let cancel = cancel_flag.clone();
            let trk = tracker.clone();
            let seg_idx = base_index + i;

            tasks.0.push(tokio::spawn(async move {
                let _permit = permit;
                if cancel.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                    return Err(MediaPipelineError::Cancelled);
                }
                trk.mark_active(seg_idx);
                let raw = match fetch_bytes_retry(
                    &client,
                    &seg.url,
                    &hdrs,
                    seg.byte_range,
                    retries,
                    Some(&trk.live_bytes),
                    cancel.as_ref(),
                )
                .await
                {
                    Ok(b) => b,
                    Err(e) => {
                        trk.mark_failed(seg_idx);
                        return Err(e);
                    }
                };
                let plain = if let Some(k) = &seg.key {
                    if let Some(key_bytes) = keys.get(&k.uri) {
                        decrypt_aes128_cbc(&raw, key_bytes, k.iv, seg.sequence)?
                    } else {
                        raw
                    }
                } else {
                    raw
                };
                trk.mark_done(seg_idx, plain.len() as u64);
                Ok::<Vec<u8>, MediaPipelineError>(plain)
            }));
        }

        let mut out = init_bytes;
        let handles = std::mem::take(&mut tasks.0);
        let count = handles.len();
        for t in handles {
            let seg_bytes = t.await.map_err(|e| {
                MediaPipelineError::Unsupported(format!("segment task panicked: {e}"))
            })??;
            out.extend_from_slice(&seg_bytes);
        }
        std::fs::write(dest, out)?;
        Ok(count)
    }

    async fn download_dash(
        &self,
        xml: &str,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        cancel_flag: Option<Arc<AtomicBool>>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        let manifest = parse_mpd(xml, &opts.manifest_url)?;
        let (video, audio) = manifest.best_video_and_audio();

        let work_dir = make_temp_work_dir(&opts.output_path)?;
        let v_count = video
            .map(|t| t.segment_urls.len() + usize::from(t.init_url.is_some()))
            .unwrap_or(0);
        let a_count = audio
            .map(|t| t.segment_urls.len() + usize::from(t.init_url.is_some()))
            .unwrap_or(0);
        let tracker = ProgressTracker::new(v_count + a_count);
        let ticker = tracker.spawn_ticker(progress_tx.clone());

        let result = match (video, audio) {
            (Some(v), Some(a)) => {
                let v_path = work_dir.join("video.fmp4");
                let a_path = work_dir.join("audio.fmp4");
                let mut total_segs = self
                    .fetch_url_list_to_file(
                        v.init_url.as_deref(),
                        &v.segment_urls,
                        &v_path,
                        opts,
                        headers,
                        cancel_flag.clone(),
                        &tracker,
                        0,
                    )
                    .await?;
                total_segs += self
                    .fetch_url_list_to_file(
                        a.init_url.as_deref(),
                        &a.segment_urls,
                        &a_path,
                        opts,
                        headers,
                        cancel_flag,
                        &tracker,
                        v_count,
                    )
                    .await?;
                tracker.stop_flag.store(true, Ordering::Relaxed);
                let _ = ticker.await;
                if let Some(tx) = &progress_tx {
                    let _ = tx.send(tracker.snapshot(0, "remuxing".into()));
                }
                let remux_res =
                    remux_video_audio(&v_path, &a_path, &opts.output_path, opts.remux_backend)
                        .await?;
                Ok(MediaDownloadSummary {
                    protocol: "DASH".to_string(),
                    output_path: opts.output_path.clone(),
                    segments_downloaded: total_segs,
                    remux_backend: remux_res.backend_used,
                    output_bytes: remux_res.output_bytes,
                })
            }
            (Some(single), None) | (None, Some(single)) => {
                let s_path = work_dir.join("stream.fmp4");
                let total_segs = self
                    .fetch_url_list_to_file(
                        single.init_url.as_deref(),
                        &single.segment_urls,
                        &s_path,
                        opts,
                        headers,
                        cancel_flag,
                        &tracker,
                        0,
                    )
                    .await?;
                tracker.stop_flag.store(true, Ordering::Relaxed);
                let _ = ticker.await;
                let remux_res =
                    remux_single_stream(&s_path, &opts.output_path, opts.remux_backend).await?;
                Ok(MediaDownloadSummary {
                    protocol: "DASH".to_string(),
                    output_path: opts.output_path.clone(),
                    segments_downloaded: total_segs,
                    remux_backend: remux_res.backend_used,
                    output_bytes: remux_res.output_bytes,
                })
            }
            (None, None) => {
                tracker.stop_flag.store(true, Ordering::Relaxed);
                let _ = ticker.await;
                Err(MediaPipelineError::Unsupported(
                    "DASH manifest has neither video nor audio track".into(),
                ))
            }
        };

        let _ = std::fs::remove_dir_all(&work_dir);
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn fetch_url_list_to_file(
        &self,
        init_url: Option<&str>,
        segment_urls: &[String],
        dest: &Path,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        cancel_flag: Option<Arc<AtomicBool>>,
        tracker: &Arc<ProgressTracker>,
        base_index: usize,
    ) -> Result<usize, MediaPipelineError> {
        let mut urls = Vec::with_capacity(segment_urls.len() + 1);
        if let Some(init) = init_url {
            urls.push(init.to_string());
        }
        urls.extend_from_slice(segment_urls);

        let sem = Arc::new(Semaphore::new(opts.concurrency.max(1)));
        let mut tasks = AbortOnDrop(Vec::with_capacity(urls.len()));
        for (i, url) in urls.into_iter().enumerate() {
            if cancel_flag.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                return Err(MediaPipelineError::Cancelled);
            }
            let permit = sem.clone().acquire_owned().await.unwrap();
            if cancel_flag.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                return Err(MediaPipelineError::Cancelled);
            }
            let client = self.client.clone();
            let hdrs = headers.clone();
            let retries = opts.max_segment_retries;
            let cancel = cancel_flag.clone();
            let trk = tracker.clone();
            let seg_idx = base_index + i;

            tasks.0.push(tokio::spawn(async move {
                let _permit = permit;
                if cancel.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                    return Err(MediaPipelineError::Cancelled);
                }
                trk.mark_active(seg_idx);
                let bytes = match fetch_bytes_retry(
                    &client,
                    &url,
                    &hdrs,
                    None,
                    retries,
                    Some(&trk.live_bytes),
                    cancel.as_ref(),
                )
                .await
                {
                    Ok(b) => b,
                    Err(e) => {
                        trk.mark_failed(seg_idx);
                        return Err(e);
                    }
                };
                trk.mark_done(seg_idx, bytes.len() as u64);
                Ok::<Vec<u8>, MediaPipelineError>(bytes)
            }));
        }

        let mut out = Vec::new();
        let handles = std::mem::take(&mut tasks.0);
        let count = handles.len();
        for t in handles {
            let chunk = t.await.map_err(|e| {
                MediaPipelineError::Unsupported(format!("segment task panicked: {e}"))
            })??;
            out.extend_from_slice(&chunk);
        }
        std::fs::write(dest, out)?;
        Ok(count)
    }
}
