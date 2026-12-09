use adm_core::TwoTierLimiter;
use reqwest::header::HeaderMap;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Semaphore};
use tracing::info;

use crate::hls::{decrypt_aes128_cbc, parse_m3u8, HlsError, HlsMediaPlaylist, HlsPlaylist};
use crate::remux::{remux_single_stream, remux_video_audio};

use super::fetch::{fetch_bytes_retry, fetch_text_retry, make_temp_work_dir};
use super::tracker::{AbortOnDrop, ProgressTracker};
use super::{
    MediaDownloadOptions, MediaDownloadSummary, MediaDownloader, MediaPipelineError,
    MediaProgressEvent,
};

impl MediaDownloader {
    pub(crate) async fn download_hls(
        &self,
        text: &str,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        cancel_flag: Option<Arc<AtomicBool>>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
        limiter: &TwoTierLimiter,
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
            .fetch_hls_media_to_file(
                &video_pl,
                &v_raw,
                opts,
                headers,
                cancel_flag.clone(),
                &tracker,
                0,
                limiter,
            )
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
                            limiter,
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
                    remux_video_audio(&v_raw, &a_path, &opts.output_path, opts.remux_backend)
                        .await?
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
        limiter: &TwoTierLimiter,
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
                Some(limiter),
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
                        None,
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
            let seg_limiter = limiter.clone();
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
}
