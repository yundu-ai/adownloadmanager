use bytes::Bytes;
use futures_util::StreamExt;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, IF_RANGE, RANGE, RETRY_AFTER,
};
use reqwest::{Client, Method, StatusCode};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{Duration, Instant};
use tracing::{debug, warn};

use crate::auth::HttpAuth;
use crate::congestion::AdaptiveCongestionController;
use crate::cookie_jar::TaskCookieJar;
use crate::engine::{DownloadControl, ProgressEvent};
use crate::error::{AdmError, Result};
use crate::probe::{send_with_redirects_and_cookies, ProbeInfo};
use crate::scheduler::DynamicSegmentScheduler;
use crate::storage::{save_checkpoint_atomic_for_part, DownloadCheckpoint, RandomAccessFile};

#[derive(Clone)]
pub(crate) struct WorkerConfig {
    pub client: Client,
    pub method: Method,
    pub url: String,
    pub base_headers: HeaderMap,
    pub body: Option<Bytes>,
    pub auth: Option<HttpAuth>,
    pub proxy_auth: Option<HttpAuth>,
    pub proxy_url_no_auth: Option<String>,
    pub if_range: Option<String>,
    pub max_retries: u32,
    pub stall_timeout: Duration,
    pub cookie_jar: Arc<TaskCookieJar>,
    pub congestion: Arc<AdaptiveCongestionController>,
}

enum SegmentError {
    RateLimited {
        retry_after: Option<String>,
        url: String,
    },
    Core(AdmError),
}

impl From<AdmError> for SegmentError {
    fn from(err: AdmError) -> Self {
        Self::Core(err)
    }
}

pub(crate) async fn worker_loop(
    worker_idx: usize,
    cfg: Arc<WorkerConfig>,
    scheduler: Arc<DynamicSegmentScheduler>,
    file: RandomAccessFile,
    control: DownloadControl,
    work_notify: Arc<Notify>,
) -> Result<()> {
    let mut consecutive_failures = 0u32;

    loop {
        if control.is_cancelled() {
            return Err(AdmError::Cancelled);
        }

        // Acquire an AIMD concurrency slot BEFORE claiming/stealing work so parked surplus
        // workers do not split active segments or hammer a rate-limited server.
        let Some(permit) = cfg
            .congestion
            .acquire_permit(&control, || scheduler.has_unfinished_work(), &work_notify)
            .await?
        else {
            work_notify.notify_waiters();
            cfg.congestion.wake_all();
            return Ok(());
        };

        let Some(lease) = scheduler.claim_or_steal_for_worker(Some(worker_idx + 1)) else {
            drop(permit);
            if !scheduler.has_unfinished_work() {
                work_notify.notify_waiters();
                cfg.congestion.wake_all();
                return Ok(());
            }
            let cancel_notified = control.cancelled_notified();
            tokio::pin!(cancel_notified);
            cancel_notified.as_mut().enable();
            if control.is_cancelled() {
                return Err(AdmError::Cancelled);
            }
            tokio::select! {
                _ = work_notify.notified() => continue,
                _ = &mut cancel_notified => return Err(AdmError::Cancelled),
                _ = tokio::time::sleep(Duration::from_millis(80)) => {
                    if !scheduler.has_unfinished_work() {
                        cfg.congestion.wake_all();
                        return Ok(());
                    }
                    continue;
                }
            }
        };

        debug!(
            worker = worker_idx,
            seg = lease.segment_id,
            start = lease.start_offset,
            end = lease.initial_end,
            stolen_from = ?lease.stolen_from,
            "worker acquired segment lease"
        );

        match fetch_segment(
            &cfg,
            lease.segment_id,
            lease.start_offset,
            lease.initial_end,
            &scheduler,
            &file,
            &control,
        )
        .await
        {
            Ok(()) => {
                drop(permit);
                consecutive_failures = 0;
                work_notify.notify_waiters();
                if !scheduler.has_unfinished_work() {
                    cfg.congestion.wake_all();
                }
            }
            Err(SegmentError::RateLimited { retry_after, url }) => {
                scheduler.release_on_error(lease.segment_id);
                drop(permit);
                work_notify.notify_waiters();

                if !scheduler.has_unfinished_work() {
                    cfg.congestion.wake_all();
                    return Ok(());
                }

                // 429 with Retry-After uses a dedicated congestion budget rather than burning
                // the short 5-retry transient failure counter.
                cfg.congestion
                    .on_rate_limited(retry_after.as_deref(), &url)?;
            }
            Err(SegmentError::Core(AdmError::Cancelled)) => {
                scheduler.release_on_error(lease.segment_id);
                drop(permit);
                return Err(AdmError::Cancelled);
            }
            Err(SegmentError::Core(e @ AdmError::ResourceModified { .. })) => {
                scheduler.release_on_error(lease.segment_id);
                drop(permit);
                return Err(e);
            }
            Err(SegmentError::Core(err)) => {
                scheduler.release_on_error(lease.segment_id);
                drop(permit);
                work_notify.notify_waiters();

                // If another healthy worker already finished the rest of the file, exit cleanly.
                if !scheduler.has_unfinished_work() {
                    cfg.congestion.wake_all();
                    return Ok(());
                }

                consecutive_failures += 1;
                warn!(
                    worker = worker_idx,
                    seg = lease.segment_id,
                    attempt = consecutive_failures,
                    error = %err,
                    "segment fetch error, releasing remaining bytes back to scheduler"
                );
                if consecutive_failures > cfg.max_retries {
                    if !scheduler.has_unfinished_work() {
                        cfg.congestion.wake_all();
                        return Ok(());
                    }
                    return Err(AdmError::RetriesExhausted {
                        attempts: consecutive_failures,
                        reason: err.to_string(),
                    });
                }

                // Back off so healthy idle workers can immediately steal the released Pending segment.
                let backoff_ms = (200u64 << consecutive_failures.min(5)).min(5_000);
                let wake_at = Instant::now() + Duration::from_millis(backoff_ms);
                loop {
                    let cancel_notified = control.cancelled_notified();
                    tokio::pin!(cancel_notified);
                    cancel_notified.as_mut().enable();
                    if control.is_cancelled() {
                        return Err(AdmError::Cancelled);
                    }
                    tokio::select! {
                        _ = &mut cancel_notified => return Err(AdmError::Cancelled),
                        _ = work_notify.notified() => {
                            if !scheduler.has_unfinished_work() {
                                cfg.congestion.wake_all();
                                return Ok(());
                            }
                        }
                        _ = tokio::time::sleep_until(wake_at) => break,
                    }
                }
            }
        }
    }
}

async fn fetch_segment(
    cfg: &WorkerConfig,
    segment_id: u64,
    start_offset: u64,
    initial_end: u64,
    scheduler: &DynamicSegmentScheduler,
    file: &RandomAccessFile,
    control: &DownloadControl,
) -> std::result::Result<(), SegmentError> {
    let mut headers = cfg.base_headers.clone();
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    let range_val = format!("bytes={}-{}", start_offset, initial_end - 1);
    headers.insert(
        RANGE,
        HeaderValue::from_str(&range_val).map_err(|e| AdmError::Protocol(e.to_string()))?,
    );
    if let Some(validator) = cfg.if_range.as_deref() {
        if let Ok(hv) = HeaderValue::from_str(validator) {
            headers.insert(IF_RANGE, hv);
        }
    }

    let cancel_notified = control.cancelled_notified();
    tokio::pin!(cancel_notified);
    cancel_notified.as_mut().enable();
    if control.is_cancelled() {
        return Err(AdmError::Cancelled.into());
    }
    let (final_url, resp) = tokio::select! {
        _ = &mut cancel_notified => return Err(AdmError::Cancelled.into()),
        r = send_with_redirects_and_cookies(
            &cfg.client,
            &cfg.method,
            &cfg.url,
            &headers,
            cfg.body.as_ref(),
            cfg.auth.as_ref(),
            cfg.proxy_auth.as_ref(),
            cfg.proxy_url_no_auth.as_deref(),
            Some(cfg.stall_timeout),
            Some(&cfg.cookie_jar),
        ) => {
            match r {
                Ok(pair) => pair,
                Err(AdmError::Stalled { timeout_ms, .. }) => {
                    return Err(AdmError::Stalled { segment_id, timeout_ms }.into());
                }
                Err(e) => return Err(e.into()),
            }
        }
    };

    let status = resp.status();
    if status == StatusCode::TOO_MANY_REQUESTS {
        let retry_after = resp
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        return Err(SegmentError::RateLimited {
            retry_after,
            url: final_url.to_string(),
        });
    }
    if status == StatusCode::OK {
        if let Some(expected) = cfg.if_range.as_deref() {
            return Err(AdmError::ResourceModified {
                expected: expected.to_string(),
                actual: "200 OK (If-Range mismatch)".to_string(),
            }
            .into());
        }
    }
    if status != StatusCode::PARTIAL_CONTENT {
        return Err(AdmError::HttpStatus {
            status: status.as_u16(),
            url: final_url.to_string(),
        }
        .into());
    }

    let mut stream = resp.bytes_stream();
    let mut stall_deadline = Instant::now() + cfg.stall_timeout;

    loop {
        let cancel_notified = control.cancelled_notified();
        tokio::pin!(cancel_notified);
        cancel_notified.as_mut().enable();
        if control.is_cancelled() {
            return Err(AdmError::Cancelled.into());
        }
        let next_item = tokio::select! {
            _ = &mut cancel_notified => return Err(AdmError::Cancelled.into()),
            res = tokio::time::timeout_at(stall_deadline, stream.next()) => {
                match res {
                    Ok(item) => item,
                    Err(_) => {
                        return Err(AdmError::Stalled {
                            segment_id,
                            timeout_ms: cfg.stall_timeout.as_millis() as u64,
                        }
                        .into());
                    }
                }
            }
        };
        let Some(item) = next_item else {
            break;
        };
        let chunk = item.map_err(AdmError::from)?;
        if chunk.is_empty() {
            continue;
        }

        let rate_cancel = control.cancelled_notified();
        tokio::pin!(rate_cancel);
        rate_cancel.as_mut().enable();
        if control.is_cancelled() {
            return Err(AdmError::Cancelled.into());
        }
        tokio::select! {
            _ = &mut rate_cancel => return Err(AdmError::Cancelled.into()),
            _ = control.acquire_rate(chunk.len()) => {}
        }
        stall_deadline = Instant::now() + cfg.stall_timeout;

        let Some(outcome) = scheduler.reserve_chunk(segment_id, chunk.len()) else {
            return Ok(());
        };
        if outcome.accepted_bytes > 0 {
            if let Err(err) =
                file.write_all_at(outcome.write_offset, &chunk[..outcome.accepted_bytes])
            {
                scheduler.cancel_reservation(segment_id);
                return Err(err.into());
            }
            cfg.congestion
                .record_healthy_bytes(outcome.accepted_bytes as u64);
        }
        let finished = scheduler.confirm_chunk(segment_id, outcome.accepted_bytes);
        if outcome.segment_finished || finished {
            return Ok(());
        }
    }

    Err(AdmError::Protocol(format!("premature EOF on segment {segment_id}")).into())
}

pub(crate) fn build_header_map(map: &HashMap<String, String>) -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    for (k, v) in map {
        let name = HeaderName::from_bytes(k.as_bytes())
            .map_err(|e| AdmError::Protocol(format!("invalid header name '{k}': {e}")))?;
        let val = HeaderValue::from_str(v)
            .map_err(|e| AdmError::Protocol(format!("invalid header value for '{k}': {e}")))?;
        headers.insert(name, val);
    }
    Ok(headers)
}

pub(crate) fn spawn_reporter(
    scheduler: Arc<DynamicSegmentScheduler>,
    part_path: PathBuf,
    url: String,
    probe: ProbeInfo,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    done_flag: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last_bytes = scheduler.snapshot().downloaded_bytes;
        let mut last_seg_bytes: HashMap<u64, u64> = HashMap::new();
        let mut last_tick = Instant::now();
        let mut emitted_initial = false;
        let mut ckpt_ticks: u32 = 0;
        let protocol_label = probe.protocol.clone();
        let probe_summary = Some(probe.probe_summary());
        while !done_flag.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let snap = scheduler.snapshot();
            let now = Instant::now();
            let dt = now.duration_since(last_tick).as_secs_f64().max(0.001);
            let delta = snap.downloaded_bytes.saturating_sub(last_bytes);
            let speed_bps = (delta as f64 / dt) as u64;
            last_bytes = snap.downloaded_bytes;
            last_tick = now;

            let mut segment_speeds = HashMap::with_capacity(snap.segments.len());
            for seg in &snap.segments {
                let dl = seg.downloaded();
                let prev = last_seg_bytes.insert(seg.id, dl).unwrap_or(0);
                let seg_delta = dl.saturating_sub(prev);
                segment_speeds.insert(seg.id, (seg_delta as f64 / dt) as u64);
            }

            let mut trace_events = Vec::new();
            if !emitted_initial {
                emitted_initial = true;
                trace_events.push(format!("probe  GET bytes=0-0 -> {}", probe.probe_summary()));
                if snap.total_size > 0 {
                    trace_events.push(format!(
                        "alloc  preallocated {:.1} MB (4 KiB aligned)",
                        snap.total_size as f64 / (1024.0 * 1024.0)
                    ));
                }
            }
            trace_events.extend(scheduler.drain_trace_events());

            let cp = DownloadCheckpoint {
                version: 1,
                url: url.clone(),
                final_url: probe.final_url.clone(),
                total_size: snap.total_size,
                etag: probe.etag.clone(),
                last_modified: probe.last_modified.clone(),
                segments: snap.segments.clone(),
            };
            let ckpt_ok = save_checkpoint_atomic_for_part(&part_path, &cp).is_ok();
            ckpt_ticks = ckpt_ticks.wrapping_add(1);
            if ckpt_ok && (ckpt_ticks == 1 || ckpt_ticks.is_multiple_of(10)) {
                trace_events.push("ckpt   atomic .adm.json updated".to_string());
            }

            if let Some(tx) = &progress_tx {
                let _ = tx.send(ProgressEvent {
                    downloaded_bytes: snap.downloaded_bytes,
                    total_bytes: Some(snap.total_size),
                    speed_bps,
                    active_workers: snap.active_workers,
                    total_splits: snap.total_splits,
                    segments: snap.segments,
                    segment_speeds,
                    protocol_label: protocol_label.clone(),
                    probe_summary: probe_summary.clone(),
                    trace_events,
                });
            }
        }
    })
}
