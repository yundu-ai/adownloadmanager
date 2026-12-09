use adm_core::TwoTierLimiter;
use reqwest::header::HeaderMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Semaphore};

use crate::dash::parse_mpd;
use crate::remux::{remux_single_stream, remux_video_audio};

use super::fetch::{fetch_bytes_retry, make_temp_work_dir};
use super::tracker::{AbortOnDrop, ProgressTracker};
use super::{
    MediaDownloadOptions, MediaDownloadSummary, MediaDownloader, MediaPipelineError,
    MediaProgressEvent,
};

impl MediaDownloader {
    pub(crate) async fn download_dash(
        &self,
        xml: &str,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        cancel_flag: Option<Arc<AtomicBool>>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
        limiter: &TwoTierLimiter,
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
                        limiter,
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
                        limiter,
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
                        limiter,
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
        limiter: &TwoTierLimiter,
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
            let seg_limiter = limiter.clone();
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
                    Some(&seg_limiter),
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
