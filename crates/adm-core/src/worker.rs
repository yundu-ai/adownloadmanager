use bytes::Bytes;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, IF_RANGE, RANGE};
use reqwest::{Client, Method, StatusCode};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{Duration, Instant};
use tracing::{debug, warn};

use crate::auth::{send_with_auth_and_proxy, HttpAuth};
use crate::engine::{DownloadControl, ProgressEvent};
use crate::error::{AdmError, Result};
use crate::probe::ProbeInfo;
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

        let Some(lease) = scheduler.claim_or_steal() else {
            if !scheduler.has_unfinished_work() {
                work_notify.notify_waiters();
                return Ok(());
            }
            tokio::select! {
                _ = work_notify.notified() => continue,
                _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
                _ = tokio::time::sleep(Duration::from_millis(100)) => {
                    if !scheduler.has_unfinished_work() {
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
                consecutive_failures = 0;
                work_notify.notify_waiters();
            }
            Err(AdmError::Cancelled) => {
                scheduler.release_on_error(lease.segment_id);
                return Err(AdmError::Cancelled);
            }
            Err(e @ AdmError::ResourceModified { .. }) => {
                scheduler.release_on_error(lease.segment_id);
                return Err(e);
            }
            Err(err) => {
                scheduler.release_on_error(lease.segment_id);
                work_notify.notify_waiters();

                // If another healthy worker already finished the rest of the file, exit cleanly.
                if !scheduler.has_unfinished_work() {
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
                    tokio::select! {
                        _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
                        _ = work_notify.notified() => {
                            if !scheduler.has_unfinished_work() {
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
) -> Result<()> {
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

    let resp = tokio::select! {
        _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
        r = send_with_auth_and_proxy(
            &cfg.client,
            &cfg.method,
            &cfg.url,
            &headers,
            cfg.body.as_ref(),
            cfg.auth.as_ref(),
            cfg.proxy_auth.as_ref(),
            cfg.proxy_url_no_auth.as_deref(),
            Some(cfg.stall_timeout),
        ) => {
            match r {
                Ok(resp) => resp,
                Err(AdmError::Stalled { timeout_ms, .. }) => {
                    return Err(AdmError::Stalled { segment_id, timeout_ms });
                }
                Err(e) => return Err(e),
            }
        }
    };

    let status = resp.status();
    if status == StatusCode::OK {
        if let Some(expected) = cfg.if_range.as_deref() {
            return Err(AdmError::ResourceModified {
                expected: expected.to_string(),
                actual: "200 OK (If-Range mismatch)".to_string(),
            });
        }
    }
    if status != StatusCode::PARTIAL_CONTENT {
        return Err(AdmError::HttpStatus {
            status: status.as_u16(),
            url: cfg.url.clone(),
        });
    }

    let mut stream = resp.bytes_stream();
    let mut stall_deadline = Instant::now() + cfg.stall_timeout;

    loop {
        if control.is_cancelled() {
            return Err(AdmError::Cancelled);
        }
        let next_item = tokio::select! {
            _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
            res = tokio::time::timeout_at(stall_deadline, stream.next()) => {
                match res {
                    Ok(item) => item,
                    Err(_) => {
                        return Err(AdmError::Stalled {
                            segment_id,
                            timeout_ms: cfg.stall_timeout.as_millis() as u64,
                        });
                    }
                }
            }
        };
        let Some(item) = next_item else {
            break;
        };
        let chunk = item?;
        if chunk.is_empty() {
            continue;
        }

        tokio::select! {
            _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
            _ = control.acquire_rate(chunk.len()) => {}
        }
        stall_deadline = Instant::now() + cfg.stall_timeout;

        let Some(outcome) = scheduler.commit_chunk(segment_id, chunk.len()) else {
            return Ok(());
        };
        if outcome.accepted_bytes > 0 {
            file.write_all_at(outcome.write_offset, &chunk[..outcome.accepted_bytes])?;
        }
        if outcome.segment_finished {
            return Ok(());
        }
    }

    Err(AdmError::Protocol(format!(
        "premature EOF on segment {segment_id}"
    )))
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

            if let Some(tx) = &progress_tx {
                let _ = tx.send(ProgressEvent {
                    downloaded_bytes: snap.downloaded_bytes,
                    total_bytes: Some(snap.total_size),
                    speed_bps,
                    active_workers: snap.active_workers,
                    total_splits: snap.total_splits,
                    segments: snap.segments.clone(),
                    segment_speeds,
                });
            }

            let cp = DownloadCheckpoint {
                version: 1,
                url: url.clone(),
                final_url: probe.final_url.clone(),
                total_size: snap.total_size,
                etag: probe.etag.clone(),
                last_modified: probe.last_modified.clone(),
                segments: snap.segments,
            };
            let _ = save_checkpoint_atomic_for_part(&part_path, &cp);
        }
    })
}
