use adm_core::{finalize_part_file, TwoTierLimiter};
use reqwest::header::HeaderMap;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::sync::{broadcast, Semaphore};

use crate::dash::{parse_mpd, parse_sidx_subsegment_ranges, DashTrack, TrackKind};
use crate::remux::{remux_single_stream_with_options, remux_video_audio_with_options};

use super::fetch::fetch_bytes_retry;
use super::fragment_store::FragmentStore;
use super::tracker::{AbortOnDrop, ProgressTracker};
use super::{
    MediaDownloadOptions, MediaDownloadSummary, MediaDownloader, MediaPipelineError,
    MediaProgressEvent, PipelineControl,
};

#[derive(Clone)]
struct DashFragmentJob {
    key: String,
    url: String,
    byte_range: Option<(u64, u64)>,
}

impl MediaDownloader {
    pub(crate) async fn download_dash(
        &self,
        xml: &str,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
        limiter: &TwoTierLimiter,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        let manifest = parse_mpd(xml, &opts.manifest_url)?;
        if manifest.is_drm_protected {
            return Err(MediaPipelineError::DrmProtected(format!(
                "DASH stream is DRM-protected ({})",
                manifest.drm_systems.join(", ")
            )));
        }

        // Route dynamic live DASH manifests (`type="dynamic"`) to the Live Recording pipeline.
        if manifest.is_dynamic {
            return self
                .record_dash_live(manifest, opts, headers, pctrl, progress_tx, limiter)
                .await;
        }

        let (default_v, default_a) = manifest.best_video_and_audio();
        let video = if opts.audio_only {
            None
        } else if let Some(ref vid) = opts.selected_video_id {
            manifest
                .tracks
                .iter()
                .find(|t| t.kind == TrackKind::Video && t.id == *vid)
                .or(default_v)
        } else {
            default_v
        };
        let audio = if let Some(ref aid) = opts.selected_audio_id {
            manifest
                .tracks
                .iter()
                .find(|t| t.kind == TrackKind::Audio && t.id == *aid)
                .or(default_a)
        } else {
            default_a
        };
        let subtitle = opts.selected_subtitle_id.as_ref().and_then(|sid| {
            manifest
                .tracks
                .iter()
                .find(|t| t.kind == TrackKind::Subtitle && t.id == *sid)
        });

        let store = Arc::new(FragmentStore::open(
            opts.effective_work_dir(),
            &opts.manifest_url,
        )?);

        // Expand tracks into concrete disk-keyed fragment jobs (resolving `SegmentBase` `sidx` boxes if present).
        let v_jobs = match video {
            Some(t) => {
                self.expand_dash_track_jobs(t, "v", &store, opts, headers, pctrl)
                    .await?
            }
            None => Vec::new(),
        };
        let a_jobs = match audio {
            Some(t) => {
                self.expand_dash_track_jobs(t, "a", &store, opts, headers, pctrl)
                    .await?
            }
            None => Vec::new(),
        };
        let s_jobs = match subtitle {
            Some(t) => {
                self.expand_dash_track_jobs(t, "s", &store, opts, headers, pctrl)
                    .await?
            }
            None => Vec::new(),
        };

        let total_planned = v_jobs.len() + a_jobs.len() + s_jobs.len();
        if total_planned == 0 {
            return Err(MediaPipelineError::Unsupported(
                "DASH manifest has no downloadable track fragments".into(),
            ));
        }

        let tracker = ProgressTracker::new(total_planned);
        let ticker = tracker.spawn_ticker(progress_tx.clone());

        let v_path = store.work_dir().join("video.fmp4");
        let a_path = store.work_dir().join("audio.fmp4");
        let s_path = store.work_dir().join("sub.vtt");
        let mut total_segs = 0usize;

        let fetch_res: Result<(Option<&Path>, Option<&Path>, Option<&Path>), MediaPipelineError> =
            async {
                let v_out = if !v_jobs.is_empty() {
                    total_segs += self
                        .fetch_jobs_to_disk(
                            &v_jobs,
                            &v_path,
                            &store,
                            opts,
                            headers,
                            pctrl,
                            &tracker,
                            0,
                            limiter,
                        )
                        .await?;
                    Some(v_path.as_path())
                } else {
                    None
                };
                let a_out = if !a_jobs.is_empty() {
                    total_segs += self
                        .fetch_jobs_to_disk(
                            &a_jobs,
                            &a_path,
                            &store,
                            opts,
                            headers,
                            pctrl,
                            &tracker,
                            v_jobs.len(),
                            limiter,
                        )
                        .await?;
                    Some(a_path.as_path())
                } else {
                    None
                };
                let s_out = if !s_jobs.is_empty() {
                    total_segs += self
                        .fetch_jobs_to_disk(
                            &s_jobs,
                            &s_path,
                            &store,
                            opts,
                            headers,
                            pctrl,
                            &tracker,
                            v_jobs.len() + a_jobs.len(),
                            limiter,
                        )
                        .await?;
                    Some(s_path.as_path())
                } else {
                    None
                };
                Ok((v_out, a_out, s_out))
            }
            .await;

        tracker.stop_flag.store(true, Ordering::Relaxed);
        let _ = ticker.await;

        let (v_opt, a_opt, s_opt) = fetch_res?;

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
                    "DASH manifest has neither video nor audio track".into(),
                ));
            }
        };

        let finalized = finalize_part_file(&part_path, &opts.output_path, opts.conflict_policy)?;
        if let Ok(owned) = Arc::try_unwrap(store) {
            owned.cleanup();
        } else {
            let _ = std::fs::remove_dir_all(opts.effective_work_dir());
        }

        Ok(MediaDownloadSummary {
            protocol: "DASH".to_string(),
            output_path: finalized.final_path,
            segments_downloaded: total_segs,
            remux_backend: remux_res.backend_used,
            output_bytes: remux_res.output_bytes,
            skipped: finalized.skipped,
            is_live_recording: false,
            recorded_duration_secs: 0,
        })
    }

    async fn expand_dash_track_jobs(
        &self,
        track: &DashTrack,
        prefix: &str,
        store: &Arc<FragmentStore>,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
    ) -> Result<Vec<DashFragmentJob>, MediaPipelineError> {
        if let Some(sb) = &track.segment_base {
            let mut jobs = Vec::new();
            let init_url = track.init_url.as_deref().unwrap_or(&sb.base_url);
            if let Some(init_range) = sb.init_range {
                jobs.push(DashFragmentJob {
                    key: format!("{prefix}_init"),
                    url: init_url.to_string(),
                    byte_range: Some(init_range),
                });
            }
            if let Some((idx_off, idx_len)) = sb.index_range {
                let sidx_key = format!("{prefix}_sidx");
                let sidx_bytes = if store.completed_fragment_len(&sidx_key).is_some() {
                    std::fs::read(store.fragment_path(&sidx_key))?
                } else {
                    let b = fetch_bytes_retry(
                        &self.client,
                        &sb.base_url,
                        headers,
                        Some((idx_off, idx_len)),
                        opts.max_segment_retries,
                        None,
                        Some(pctrl),
                        None,
                    )
                    .await?;
                    store.write_fragment(&sidx_key, &b)?;
                    b
                };
                let end_incl = idx_off.saturating_add(idx_len).saturating_sub(1);
                let sub_ranges = parse_sidx_subsegment_ranges(&sidx_bytes, end_incl);
                if !sub_ranges.is_empty() {
                    for (i, r) in sub_ranges.into_iter().enumerate() {
                        jobs.push(DashFragmentJob {
                            key: format!("{prefix}_{i:06}"),
                            url: sb.base_url.clone(),
                            byte_range: Some(r),
                        });
                    }
                    return Ok(jobs);
                }
            }
            // Fallback when `SegmentBase` has no parseable `sidx`: fetch entire base file as single range/body.
            jobs.clear();
            jobs.push(DashFragmentJob {
                key: format!("{prefix}_000000"),
                url: sb.base_url.clone(),
                byte_range: None,
            });
            return Ok(jobs);
        }

        let mut jobs = Vec::with_capacity(track.segment_urls.len() + 1);
        if let Some(init) = &track.init_url {
            jobs.push(DashFragmentJob {
                key: format!("{prefix}_init"),
                url: init.clone(),
                byte_range: None,
            });
        }
        for (i, url) in track.segment_urls.iter().enumerate() {
            jobs.push(DashFragmentJob {
                key: format!("{prefix}_{i:06}"),
                url: url.clone(),
                byte_range: None,
            });
        }
        Ok(jobs)
    }

    #[allow(clippy::too_many_arguments)]
    async fn fetch_jobs_to_disk(
        &self,
        jobs: &[DashFragmentJob],
        dest: &Path,
        store: &Arc<FragmentStore>,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        tracker: &Arc<ProgressTracker>,
        base_index: usize,
        limiter: &TwoTierLimiter,
    ) -> Result<usize, MediaPipelineError> {
        let sem = Arc::new(Semaphore::new(opts.concurrency.max(1)));
        let mut tasks = AbortOnDrop(Vec::new());
        let mut concat_keys = Vec::with_capacity(jobs.len());

        for (i, job) in jobs.iter().cloned().enumerate() {
            concat_keys.push(job.key.clone());
            let seg_idx = base_index + i;

            if let Some(existing_len) = store.completed_fragment_len(&job.key) {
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
            let hdrs = headers.clone();
            let retries = opts.max_segment_retries;
            let ctrl = pctrl.clone();
            let trk = tracker.clone();
            let seg_limiter = limiter.clone();
            let frag_store = store.clone();

            tasks.0.push(tokio::spawn(async move {
                let _permit = permit;
                if ctrl.is_cancelled() {
                    return Err(MediaPipelineError::Cancelled);
                }
                trk.mark_active(seg_idx);
                let bytes = match fetch_bytes_retry(
                    &client,
                    &job.url,
                    &hdrs,
                    job.byte_range,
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
                if let Err(e) = frag_store.write_fragment(&job.key, &bytes) {
                    trk.mark_failed(seg_idx);
                    return Err(e.into());
                }
                trk.mark_done(seg_idx, bytes.len() as u64);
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
        Ok(jobs.len())
    }
}
