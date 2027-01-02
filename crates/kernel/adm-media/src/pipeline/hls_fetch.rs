use adm_core::{TwoTierLimiter, finalize_part_file};
use reqwest::header::HeaderMap;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::{Semaphore, broadcast};
use tracing::info;

use crate::hls::{HlsError, HlsMediaPlaylist, HlsPlaylist, decrypt_aes128_cbc, parse_m3u8};
use crate::remux::{remux_single_stream_with_options, remux_video_audio_with_options};

use super::fetch::{fetch_bytes_retry, fetch_text_retry};
use super::fragment_store::FragmentStore;
pub use super::hls_validation::detect_hls_drm_method;
use super::hls_validation::{
    validate_hls_init_section, validate_hls_segment, validate_saved_hls_init_section,
    validate_saved_hls_segment,
};
use super::tracker::{AbortOnDrop, ProgressTracker};
use super::{
    MediaDownloadOptions, MediaDownloadSummary, MediaDownloader, MediaPipelineError,
    MediaProgressEvent, PipelineControl,
};

impl MediaDownloader {
    pub(crate) async fn download_hls(
        &self,
        text: &str,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
        limiter: &TwoTierLimiter,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        let parsed = parse_m3u8(text, &opts.manifest_url)?;
        let (video_pl, audio_pl, subtitle_pl) = match parsed {
            HlsPlaylist::Media(pl) => (Some((opts.manifest_url.clone(), pl)), None, None),
            HlsPlaylist::Master(master) => {
                if !master.session_drm_systems.is_empty() {
                    return Err(MediaPipelineError::DrmProtected(format!(
                        "HLS master playlist uses DRM ({})",
                        master.session_drm_systems.join(", ")
                    )));
                }
                let chosen_variant = if opts.audio_only {
                    None
                } else if let Some(ref vid) = opts.selected_video_id {
                    master
                        .variants
                        .iter()
                        .enumerate()
                        .find(|(idx, v)| v.url == *vid || format!("hls_v_{idx}") == *vid)
                        .map(|(_, v)| v)
                        .or_else(|| master.variants.first())
                } else {
                    master.variants.first()
                };

                let v_pl = if let Some(v) = chosen_variant {
                    info!(url = %v.url, bw = v.bandwidth, "selected HLS variant");
                    let v_text =
                        fetch_text_retry(&self.client, &v.url, headers, opts.max_segment_retries)
                            .await?;
                    let HlsPlaylist::Media(pl) = parse_m3u8(&v_text, &v.url)? else {
                        return Err(MediaPipelineError::Unsupported(
                            "variant URL did not resolve to a media playlist".into(),
                        ));
                    };
                    Some((v.url.clone(), pl))
                } else {
                    None
                };

                let chosen_audio = if let Some(ref aid) = opts.selected_audio_id {
                    master
                        .audio_renditions
                        .iter()
                        .enumerate()
                        .find(|(idx, r)| {
                            r.url.as_deref() == Some(aid.as_str())
                                || format!("hls_a_{idx}") == *aid
                                || r.name.eq_ignore_ascii_case(aid)
                        })
                        .map(|(_, r)| r)
                } else if let Some(v) = chosen_variant {
                    v.audio_group.as_ref().and_then(|group| {
                        master
                            .audio_renditions
                            .iter()
                            .find(|r| &r.group_id == group && r.default && r.url.is_some())
                            .or_else(|| {
                                master
                                    .audio_renditions
                                    .iter()
                                    .find(|r| &r.group_id == group && r.url.is_some())
                            })
                    })
                } else {
                    master
                        .audio_renditions
                        .iter()
                        .find(|r| r.default && r.url.is_some())
                        .or_else(|| master.audio_renditions.iter().find(|r| r.url.is_some()))
                };

                let a_pl = if let Some(rend) = chosen_audio {
                    if let Some(a_url) = &rend.url {
                        let a_text = fetch_text_retry(
                            &self.client,
                            a_url,
                            headers,
                            opts.max_segment_retries,
                        )
                        .await?;
                        match parse_m3u8(&a_text, a_url)? {
                            HlsPlaylist::Media(pl) => Some((a_url.clone(), pl)),
                            _ => None,
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };

                let s_pl = if let Some(ref sid) = opts.selected_subtitle_id {
                    let chosen_sub = master
                        .subtitle_renditions
                        .iter()
                        .enumerate()
                        .find(|(idx, r)| {
                            r.url.as_deref() == Some(sid.as_str())
                                || format!("hls_s_{idx}") == *sid
                                || r.name.eq_ignore_ascii_case(sid)
                        })
                        .and_then(|(_, r)| r.url.as_deref());
                    if let Some(s_url) = chosen_sub {
                        let s_text = fetch_text_retry(
                            &self.client,
                            s_url,
                            headers,
                            opts.max_segment_retries,
                        )
                        .await?;
                        match parse_m3u8(&s_text, s_url)? {
                            HlsPlaylist::Media(pl) => Some(pl),
                            _ => None,
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                (v_pl, a_pl, s_pl)
            }
        };

        // Check for DRM-encrypted Media Fragments (SAMPLE-AES / FairPlay / Widevine / PlayReady) per ADR-0006.
        for (_, pl) in video_pl.iter().chain(audio_pl.iter()) {
            if let Some(drm_method) = detect_hls_drm_method(pl) {
                return Err(MediaPipelineError::DrmProtected(format!(
                    "HLS stream uses DRM encryption ({drm_method})"
                )));
            }
        }

        // Route live HLS playlists (missing `#EXT-X-ENDLIST`) to the Live Recording pipeline.
        if video_pl.as_ref().is_some_and(|(_, p)| p.is_live())
            || audio_pl.as_ref().is_some_and(|(_, p)| p.is_live())
        {
            return self
                .record_hls_live(
                    video_pl,
                    audio_pl,
                    opts,
                    headers,
                    pctrl,
                    progress_tx,
                    limiter,
                )
                .await;
        }

        let video_pl = video_pl.map(|(_, p)| p);
        let audio_pl = audio_pl.map(|(_, p)| p);

        let store = Arc::new(FragmentStore::open(
            opts.effective_work_dir(),
            &opts.manifest_url,
        )?);
        let v_segs = video_pl.as_ref().map(|p| p.segments.len()).unwrap_or(0);
        let a_segs = audio_pl.as_ref().map(|p| p.segments.len()).unwrap_or(0);
        let s_segs = subtitle_pl.as_ref().map(|p| p.segments.len()).unwrap_or(0);
        let total_planned = v_segs + a_segs + s_segs;
        if total_planned == 0 {
            return Err(MediaPipelineError::Unsupported(
                "HLS playlist contains no media fragments".into(),
            ));
        }

        let tracker = ProgressTracker::new(total_planned);
        let ticker = tracker.spawn_ticker(progress_tx.clone());

        let v_raw = store.work_dir().join("video.raw");
        let a_raw = store.work_dir().join("audio.raw");
        let s_raw = store.work_dir().join("sub.vtt");
        let mut total_segs = 0usize;

        let fetch_res: Result<(Option<&Path>, Option<&Path>, Option<&Path>), MediaPipelineError> =
            async {
                let v_out = if let Some(ref v_pl) = video_pl {
                    total_segs += self
                        .fetch_hls_media_to_disk(
                            v_pl, "v", &v_raw, &store, opts, headers, pctrl, &tracker, 0, limiter,
                        )
                        .await?;
                    Some(v_raw.as_path())
                } else {
                    None
                };
                let a_out = if let Some(ref a_pl) = audio_pl {
                    total_segs += self
                        .fetch_hls_media_to_disk(
                            a_pl, "a", &a_raw, &store, opts, headers, pctrl, &tracker, v_segs,
                            limiter,
                        )
                        .await?;
                    Some(a_raw.as_path())
                } else {
                    None
                };
                let s_out = if let Some(ref s_pl) = subtitle_pl {
                    total_segs += self
                        .fetch_hls_media_to_disk(
                            s_pl,
                            "s",
                            &s_raw,
                            &store,
                            opts,
                            headers,
                            pctrl,
                            &tracker,
                            v_segs + a_segs,
                            limiter,
                        )
                        .await?;
                    Some(s_raw.as_path())
                } else {
                    None
                };
                Ok((v_out, a_out, s_out))
            }
            .await;

        tracker.stop_flag.store(true, Ordering::Relaxed);
        let _ = ticker.await;

        let (v_opt, a_opt, s_opt) = match fetch_res {
            Ok(outputs) => outputs,
            Err(e) => {
                if matches!(&e, MediaPipelineError::Unsupported(_)) {
                    let _ = std::fs::remove_dir_all(store.work_dir());
                }
                return Err(e);
            }
        };

        if let Some(tx) = &progress_tx {
            let _ = tx.send(tracker.snapshot(0, "remuxing".into()));
        }

        let part_path = opts.effective_part_path();
        if let Some(parent) = part_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let sub_slice: Vec<&Path> = s_opt.into_iter().collect();
        let remux_res = match (v_opt, a_opt) {
            (Some(vp), Some(ap)) => {
                remux_video_audio_with_options(
                    vp,
                    ap,
                    &part_path,
                    opts.remux_backend,
                    opts.ffmpeg_path.as_deref(),
                    &sub_slice,
                )
                .await?
            }
            (Some(sp), None) | (None, Some(sp)) => {
                remux_single_stream_with_options(
                    sp,
                    &part_path,
                    opts.remux_backend,
                    opts.ffmpeg_path.as_deref(),
                    &sub_slice,
                )
                .await?
            }
            (None, None) => {
                return Err(MediaPipelineError::Unsupported(
                    "no HLS stream selected".into(),
                ));
            }
        };

        let finalized = finalize_part_file(&part_path, &opts.output_path, opts.conflict_policy)?;
        // Clean up persistent fragment store only after atomic rename succeeds.
        if let Ok(owned) = Arc::try_unwrap(store) {
            owned.cleanup();
        } else {
            let _ = std::fs::remove_dir_all(opts.effective_work_dir());
        }

        Ok(MediaDownloadSummary {
            protocol: "HLS".to_string(),
            output_path: finalized.final_path,
            segments_downloaded: total_segs,
            remux_backend: remux_res.backend_used,
            output_bytes: remux_res.output_bytes,
            skipped: finalized.skipped,
            is_live_recording: false,
            recorded_duration_secs: 0,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn fetch_hls_media_to_disk(
        &self,
        pl: &HlsMediaPlaylist,
        prefix: &str,
        dest: &Path,
        store: &Arc<FragmentStore>,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        tracker: &Arc<ProgressTracker>,
        base_index: usize,
        limiter: &TwoTierLimiter,
    ) -> Result<usize, MediaPipelineError> {
        let mut concat_keys = Vec::with_capacity(pl.segments.len() + 1);

        if let Some(map_url) = &pl.init_map_url {
            let init_key = format!("{prefix}_init");
            if store.completed_fragment_len(&init_key).is_some() {
                validate_saved_hls_init_section(&store.fragment_path(&init_key))?;
            } else {
                let init_bytes = fetch_bytes_retry(
                    &self.client,
                    map_url,
                    headers,
                    None,
                    opts.max_segment_retries,
                    Some(&tracker.live_bytes),
                    Some(pctrl),
                    Some(limiter),
                )
                .await?;
                validate_hls_init_section(&init_bytes)?;
                store.write_fragment(&init_key, &init_bytes)?;
            }
            concat_keys.push(init_key);
        }

        // Only fetch AES-128 keys for Media Fragments that are not already persisted on disk.
        let mut key_cache: HashMap<String, [u8; 16]> = HashMap::new();
        for (i, seg) in pl.segments.iter().enumerate() {
            let frag_key = format!("{prefix}_{i:06}");
            if store.completed_fragment_len(&frag_key).is_some() {
                continue;
            }
            if let Some(k) = &seg.key {
                if k.method.eq_ignore_ascii_case("AES-128") && !key_cache.contains_key(&k.uri) {
                    let raw = fetch_bytes_retry(
                        &self.client,
                        &k.uri,
                        headers,
                        None,
                        opts.max_segment_retries,
                        None,
                        Some(pctrl),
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
        let mut tasks = AbortOnDrop(Vec::new());

        for (i, seg) in pl.segments.iter().cloned().enumerate() {
            let frag_key = format!("{prefix}_{i:06}");
            concat_keys.push(frag_key.clone());
            let seg_idx = base_index + i;

            // Resume fast-path: skip Media Fragments already safely persisted on disk.
            if let Some(existing_len) = store.completed_fragment_len(&frag_key) {
                validate_saved_hls_segment(&store.fragment_path(&frag_key), prefix, i)?;
                tracker.mark_precompleted(seg_idx, existing_len);
                continue;
            }

            if pctrl.is_cancelled() {
                return Err(MediaPipelineError::Cancelled);
            }
            let permit = sem.clone().acquire_owned().await.unwrap();
            if pctrl.is_cancelled() {
                return Err(MediaPipelineError::Cancelled);
            }

            let client = self.client.clone();
            let keys = key_cache.clone();
            let hdrs = headers.clone();
            let retries = opts.max_segment_retries;
            let ctrl = pctrl.clone();
            let trk = tracker.clone();
            let seg_limiter = limiter.clone();
            let frag_store = store.clone();
            let seg_prefix = prefix.to_string();

            tasks.0.push(tokio::spawn(async move {
                let _permit = permit;
                if ctrl.is_cancelled() {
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
                    Some(&ctrl),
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
                        match decrypt_aes128_cbc(&raw, key_bytes, k.iv, seg.sequence) {
                            Ok(p) => p,
                            Err(e) => {
                                trk.mark_failed(seg_idx);
                                return Err(e.into());
                            }
                        }
                    } else {
                        raw
                    }
                } else {
                    raw
                };
                if let Err(e) = validate_hls_segment(&seg_prefix, i, &plain) {
                    trk.mark_failed(seg_idx);
                    return Err(e);
                }
                if let Err(e) = frag_store.write_fragment(&frag_key, &plain) {
                    trk.mark_failed(seg_idx);
                    return Err(e.into());
                }
                trk.mark_done(seg_idx, plain.len() as u64);
                Ok::<(), MediaPipelineError>(())
            }));
        }

        tasks.0.reverse();
        while let Some(t) = tasks.0.pop() {
            t.await.map_err(|e| {
                MediaPipelineError::Unsupported(format!("segment task panicked: {e}"))
            })??;
        }
        store
            .concat_fragments_to_file_async(concat_keys, dest.to_path_buf())
            .await?;
        Ok(pl.segments.len())
    }
}
