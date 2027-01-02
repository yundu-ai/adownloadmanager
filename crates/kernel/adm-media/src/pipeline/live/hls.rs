use adm_core::TwoTierLimiter;
use reqwest::header::HeaderMap;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::warn;

use crate::hls::{decrypt_aes128_cbc, parse_m3u8, HlsError, HlsMediaPlaylist, HlsPlaylist};

use super::super::fetch::{fetch_bytes_retry, fetch_text_retry};
use super::super::fragment_store::FragmentStore;
use super::super::hls_validation::{validate_hls_init_section, validate_hls_segment};
use super::super::{
    LiveWaitOutcome, MediaDownloadOptions, MediaDownloadSummary, MediaDownloader,
    MediaPipelineError, MediaProgressEvent, PipelineControl,
};
use super::{compute_poll_interval, is_stream_ended_http_error, LiveMetrics};

struct HlsLiveTrack {
    playlist_url: String,
    prefix: &'static str,
    init_fetched: bool,
    seen: HashSet<(String, Option<(u64, u64)>)>,
    recorded_keys: Vec<String>,
    key_cache: HashMap<String, [u8; 16]>,
    seg_counter: usize,
    ended: bool,
    target_duration: f64,
}

impl HlsLiveTrack {
    fn new(playlist_url: String, prefix: &'static str, pl: &HlsMediaPlaylist) -> Self {
        Self {
            playlist_url,
            prefix,
            init_fetched: false,
            seen: HashSet::new(),
            recorded_keys: Vec::new(),
            key_cache: HashMap::new(),
            seg_counter: 0,
            ended: pl.is_endlist,
            target_duration: pl.target_duration,
        }
    }
}

impl MediaDownloader {
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn record_hls_live(
        &self,
        initial_video: Option<(String, HlsMediaPlaylist)>,
        initial_audio: Option<(String, HlsMediaPlaylist)>,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
        limiter: &TwoTierLimiter,
    ) -> Result<MediaDownloadSummary, MediaPipelineError> {
        let store = Arc::new(FragmentStore::open(
            opts.effective_work_dir(),
            &opts.manifest_url,
        )?);
        let mut metrics = LiveMetrics::new();
        metrics.emit(progress_tx.as_ref(), "recording");

        let mut v_state = initial_video
            .as_ref()
            .map(|(url, pl)| HlsLiveTrack::new(url.clone(), "v", pl));
        let mut a_state = initial_audio
            .as_ref()
            .map(|(url, pl)| HlsLiveTrack::new(url.clone(), "a", pl));
        let mut cur_v_pl = initial_video.map(|(_, pl)| pl);
        let mut cur_a_pl = initial_audio.map(|(_, pl)| pl);
        let audio_is_primary = v_state.is_none();

        loop {
            if pctrl.is_cancelled() {
                return Err(MediaPipelineError::Cancelled);
            }
            let mut stop_now = pctrl.is_stop_and_save();

            if !stop_now {
                if let (Some(st), Some(pl)) = (v_state.as_mut(), cur_v_pl.as_ref()) {
                    if self
                        .ingest_hls_live_playlist(
                            st,
                            pl,
                            true,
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

            if !stop_now {
                if let (Some(st), Some(pl)) = (a_state.as_mut(), cur_a_pl.as_ref()) {
                    if self
                        .ingest_hls_live_playlist(
                            st,
                            pl,
                            audio_is_primary,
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

            let all_ended = v_state.as_ref().is_none_or(|s| s.ended)
                && a_state.as_ref().is_none_or(|s| s.ended);
            if stop_now || all_ended || pctrl.is_stop_and_save() || metrics.hit_safety_cap(opts) {
                break;
            }

            let target_hint = v_state
                .as_ref()
                .map(|s| s.target_duration)
                .or_else(|| a_state.as_ref().map(|s| s.target_duration))
                .unwrap_or(2.0);
            let poll_dur = compute_poll_interval(
                opts.live_poll_interval_override_ms,
                target_hint * 0.5,
                1.0,
            );

            match pctrl.wait_live_poll(poll_dur).await {
                LiveWaitOutcome::Cancelled => return Err(MediaPipelineError::Cancelled),
                LiveWaitOutcome::StopAndSave => break,
                LiveWaitOutcome::Elapsed => {}
            }

            if let Some(st) = v_state.as_mut() {
                if !st.ended {
                    if !self
                        .refresh_hls_live_track(
                            st,
                            &mut cur_v_pl,
                            opts,
                            headers,
                            pctrl,
                            metrics.recorded_segments,
                        )
                        .await?
                    {
                        break;
                    }
                }
            }

            if let Some(st) = a_state.as_mut() {
                if !st.ended {
                    if !self
                        .refresh_hls_live_track(
                            st,
                            &mut cur_a_pl,
                            opts,
                            headers,
                            pctrl,
                            metrics.recorded_segments,
                        )
                        .await?
                    {
                        break;
                    }
                }
            }
        }

        self.finalize_live_recording(
            "HLS",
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

    async fn refresh_hls_live_track(
        &self,
        st: &mut HlsLiveTrack,
        slot: &mut Option<HlsMediaPlaylist>,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        recorded_segments: usize,
    ) -> Result<bool, MediaPipelineError> {
        match fetch_text_retry(
            &self.client,
            &st.playlist_url,
            headers,
            opts.max_segment_retries.min(2),
        )
        .await
        {
            Ok(txt) => {
                if let HlsPlaylist::Media(pl) = parse_m3u8(&txt, &st.playlist_url)? {
                    st.ended = pl.is_endlist;
                    st.target_duration = pl.target_duration;
                    *slot = Some(pl);
                }
                Ok(true)
            }
            Err(_) if pctrl.is_stop_and_save() => Ok(false),
            Err(e) if recorded_segments > 0 && is_stream_ended_http_error(&e) => {
                warn!(error = %e, "live HLS playlist ended (404/410); saving recorded segments");
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn ingest_hls_live_playlist(
        &self,
        track: &mut HlsLiveTrack,
        pl: &HlsMediaPlaylist,
        is_primary_clock: bool,
        store: &Arc<FragmentStore>,
        opts: &MediaDownloadOptions,
        headers: &HeaderMap,
        pctrl: &PipelineControl,
        limiter: &TwoTierLimiter,
        metrics: &mut LiveMetrics,
        progress_tx: Option<&broadcast::Sender<MediaProgressEvent>>,
    ) -> Result<bool, MediaPipelineError> {
        if !track.init_fetched {
            if let Some(map_url) = &pl.init_map_url {
                let init_bytes = fetch_bytes_retry(
                    &self.client,
                    map_url,
                    headers,
                    None,
                    opts.max_segment_retries,
                    None,
                    Some(pctrl),
                    Some(limiter),
                )
                .await?;
                validate_hls_init_section(&init_bytes)?;
                let init_key = format!("{}_init", track.prefix);
                store.write_fragment(&init_key, &init_bytes)?;
                track.recorded_keys.push(init_key);
                metrics.downloaded_bytes += init_bytes.len() as u64;
                track.init_fetched = true;
            }
        }

        for seg in &pl.segments {
            if pctrl.is_cancelled() {
                return Err(MediaPipelineError::Cancelled);
            }
            if pctrl.is_stop_and_save() || metrics.hit_safety_cap(opts) {
                return Ok(true);
            }
            let dedup_key = (seg.url.clone(), seg.byte_range);
            if !track.seen.insert(dedup_key) {
                continue;
            }

            if let Some(k) = &seg.key {
                if k.method.eq_ignore_ascii_case("AES-128") && !track.key_cache.contains_key(&k.uri)
                {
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
                    track.key_cache.insert(k.uri.clone(), arr);
                }
            }

            let raw = fetch_bytes_retry(
                &self.client,
                &seg.url,
                headers,
                seg.byte_range,
                opts.max_segment_retries,
                None,
                Some(pctrl),
                Some(limiter),
            )
            .await?;

            let plain = if let Some(k) = &seg.key {
                if let Some(key_bytes) = track.key_cache.get(&k.uri) {
                    decrypt_aes128_cbc(&raw, key_bytes, k.iv, seg.sequence)?
                } else {
                    raw
                }
            } else {
                raw
            };

            validate_hls_segment(&track.prefix, track.seg_counter, &plain)?;
            let frag_key = format!("{}_{:06}", track.prefix, track.seg_counter);
            track.seg_counter += 1;
            store.write_fragment(&frag_key, &plain)?;
            track.recorded_keys.push(frag_key);

            metrics.downloaded_bytes += plain.len() as u64;
            metrics.recorded_segments += 1;
            if is_primary_clock {
                metrics.recorded_duration_secs += seg.duration.max(0.0);
            }
            metrics.emit(progress_tx, "recording");

            if pctrl.is_stop_and_save() || metrics.hit_safety_cap(opts) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
