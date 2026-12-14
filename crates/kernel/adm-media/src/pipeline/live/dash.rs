use adm_core::TwoTierLimiter;
use reqwest::header::HeaderMap;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::warn;

use crate::dash::{parse_mpd, DashManifest, DashTrack, TrackKind};

use super::super::fetch::{fetch_bytes_retry, fetch_text_retry};
use super::super::fragment_store::FragmentStore;
use super::super::{
    LiveWaitOutcome, MediaDownloadOptions, MediaDownloadSummary, MediaDownloader,
    MediaPipelineError, MediaProgressEvent, PipelineControl,
};
use super::{compute_poll_interval, is_stream_ended_http_error, LiveMetrics};

struct DashLiveTrack {
    track_id: String,
    prefix: &'static str,
    init_fetched: bool,
    seen_urls: HashSet<String>,
    recorded_keys: Vec<String>,
    seg_counter: usize,
}

impl DashLiveTrack {
    fn new(track_id: String, prefix: &'static str) -> Self {
        Self {
            track_id,
            prefix,
            init_fetched: false,
            seen_urls: HashSet::new(),
            recorded_keys: Vec::new(),
            seg_counter: 0,
        }
    }
}

impl MediaDownloader {
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn record_dash_live(
        &self,
        initial_manifest: DashManifest,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
        limiter: &TwoTierLimiter,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        let (init_v, init_a) = select_dash_tracks(&initial_manifest, opts);
        if init_v.is_none() && init_a.is_none() {
            return Err(MediaPipelineError::Unsupported(
                "dynamic DASH manifest has neither video nor audio track".into(),
            ));
        }

        let store = Arc::new(FragmentStore::open(
            opts.effective_work_dir(),
            &opts.manifest_url,
        )?);
        let mut metrics = LiveMetrics::new();
        metrics.emit(progress_tx.as_ref(), "recording");

        let mut v_state = init_v.map(|t| DashLiveTrack::new(t.id.clone(), "v"));
        let mut a_state = init_a.map(|t| DashLiveTrack::new(t.id.clone(), "a"));
        let audio_is_primary = v_state.is_none();
        let mut manifest = initial_manifest;

        loop {
            if pctrl.is_cancelled() {
                return Err(MediaPipelineError::Cancelled);
            }
            let mut stop_now = pctrl.is_stop_and_save();
            let fallback_dur = manifest.minimum_update_period_secs.unwrap_or(2.0);

            if !stop_now {
                if let Some(st) = v_state.as_mut() {
                    if let Some(track) = find_dash_track(&manifest, &st.track_id, TrackKind::Video) {
                        if self
                            .ingest_dash_live_track(
                                st,
                                track,
                                true,
                                fallback_dur,
                                &store,
                                opts,
                                headers,
                                pctrl,
                                limiter,
                                &mut metrics,
                                progress_tx.as_ref(),
                            )
                            .await?
                        {
                            stop_now = true;
                        }
                    }
                }
            }

            if !stop_now {
                if let Some(st) = a_state.as_mut() {
                    if let Some(track) = find_dash_track(&manifest, &st.track_id, TrackKind::Audio) {
                        if self
                            .ingest_dash_live_track(
                                st,
                                track,
                                audio_is_primary,
                                fallback_dur,
                                &store,
                                opts,
                                headers,
                                pctrl,
                                limiter,
                                &mut metrics,
                                progress_tx.as_ref(),
                            )
                            .await?
                        {
                            stop_now = true;
                        }
                    }
                }
            }

            if stop_now
                || !manifest.is_dynamic
                || pctrl.is_stop_and_save()
                || metrics.hit_safety_cap(opts)
            {
                break;
            }

            let poll_dur = compute_poll_interval(
                opts.live_poll_interval_override_ms,
                manifest.minimum_update_period_secs.unwrap_or(2.0),
                2.0,
            );
            match pctrl.wait_live_poll(poll_dur).await {
                LiveWaitOutcome::Cancelled => return Err(MediaPipelineError::Cancelled),
                LiveWaitOutcome::StopAndSave => break,
                LiveWaitOutcome::Elapsed => {}
            }

            match fetch_text_retry(
                &self.client,
                &opts.manifest_url,
                headers,
                opts.max_segment_retries.min(2),
            )
            .await
            {
                Ok(xml) => {
                    manifest = parse_mpd(&xml, &opts.manifest_url)?;
                    if manifest.is_drm_protected {
                        return Err(MediaPipelineError::DrmProtected(format!(
                            "DASH stream is DRM-protected ({})",
                            manifest.drm_systems.join(", ")
                        )));
                    }
                }
                Err(_) if pctrl.is_stop_and_save() => break,
                Err(e) if metrics.recorded_segments > 0 && is_stream_ended_http_error(&e) => {
                    warn!(error = %e, "dynamic DASH MPD ended (404/410); saving recorded segments");
                    break;
                }
                Err(e) => return Err(e),
            }
        }

        self.finalize_live_recording(
            "DASH",
            store,
            v_state.map(|s| s.recorded_keys),
            a_state.map(|s| s.recorded_keys),
            opts,
            pctrl,
            &mut metrics,
            progress_tx.as_ref(),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn ingest_dash_live_track(
        &self,
        state: &mut DashLiveTrack,
        track: &DashTrack,
        is_primary_clock: bool,
        fallback_seg_dur: f64,
        store: &Arc<FragmentStore>,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        limiter: &TwoTierLimiter,
        metrics: &mut LiveMetrics,
        progress_tx: Option<&broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<bool, MediaPipelineError> {
        if !state.init_fetched {
            if let Some(init_url) = &track.init_url {
                let bytes = fetch_bytes_retry(
                    &self.client,
                    init_url,
                    headers,
                    None,
                    opts.max_segment_retries,
                    None,
                    Some(pctrl),
                    Some(limiter),
                )
                .await?;
                let init_key = format!("{}_init", state.prefix);
                store.write_fragment(&init_key, &bytes)?;
                state.recorded_keys.push(init_key);
                metrics.downloaded_bytes += bytes.len() as u64;
                state.init_fetched = true;
            }
        }

        for (idx, seg_url) in track.segment_urls.iter().enumerate() {
            if pctrl.is_cancelled() {
                return Err(MediaPipelineError::Cancelled);
            }
            if pctrl.is_stop_and_save() || metrics.hit_safety_cap(opts) {
                return Ok(true);
            }
            if !state.seen_urls.insert(seg_url.clone()) {
                continue;
            }

            let bytes = fetch_bytes_retry(
                &self.client,
                seg_url,
                headers,
                None,
                opts.max_segment_retries,
                None,
                Some(pctrl),
                Some(limiter),
            )
            .await?;

            let frag_key = format!("{}_{:06}", state.prefix, state.seg_counter);
            state.seg_counter += 1;
            store.write_fragment(&frag_key, &bytes)?;
            state.recorded_keys.push(frag_key);

            metrics.downloaded_bytes += bytes.len() as u64;
            metrics.recorded_segments += 1;
            if is_primary_clock {
                let dur = track
                    .segment_durations_secs
                    .get(idx)
                    .copied()
                    .unwrap_or(fallback_seg_dur);
                metrics.recorded_duration_secs += dur.max(0.0);
            }
            metrics.emit(progress_tx, "recording");

            if pctrl.is_stop_and_save() || metrics.hit_safety_cap(opts) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn select_dash_tracks<'a>(
    manifest: &'a DashManifest,
    opts: &MediaDownloadOptions,
) -> (Option<&'a DashTrack>, Option<&'a DashTrack>) {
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
    (video, audio)
}

fn find_dash_track<'a>(
    manifest: &'a DashManifest,
    id: &str,
    kind: TrackKind,
) -> Option<&'a DashTrack> {
    manifest
        .tracks
        .iter()
        .find(|t| t.kind == kind && t.id == id)
        .or_else(|| {
            manifest
                .tracks
                .iter()
                .filter(|t| t.kind == kind)
                .max_by_key(|t| t.bandwidth)
        })
}
