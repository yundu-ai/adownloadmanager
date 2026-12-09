use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, IF_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{Duration, Instant};
use tracing::{debug, warn};

use crate::engine::{DownloadControl, ProgressEvent};
use crate::error::{AdmError, Result};
use crate::probe::ProbeInfo;
use crate::scheduler::DynamicSegmentScheduler;
use crate::storage::{save_checkpoint_atomic, DownloadCheckpoint, RandomAccessFile};

#[allow(clippy::too_many_arguments)]
pub(crate) async fn worker_loop(
    worker_idx: usize,
    client: Client,
    url: String,
    base_headers: HeaderMap,
    if_range: Option<String>,
    scheduler: Arc<DynamicSegmentScheduler>,
    file: RandomAccessFile,
    control: DownloadControl,
    work_notify: Arc<Notify>,
    max_retries: u32,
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
            &client,
            &url,
            &base_headers,
            if_range.as_deref(),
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
                consecutive_failures += 1;
                warn!(
                    worker = worker_idx,
                    seg = lease.segment_id,
                    attempt = consecutive_failures,
                    error = %err,
                    "segment fetch error, releasing remaining bytes back to scheduler"
                );
                if consecutive_failures > max_retries {
                    return Err(AdmError::RetriesExhausted {
                        attempts: consecutive_failures,
                        reason: err.to_string(),
                    });
                }
                let backoff_ms = (200u64 << consecutive_failures.min(5)).min(5_000);
                tokio::select! {
                    _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
                    _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => {}
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn fetch_segment(
    client: &Client,
    url: &str,
    base_headers: &HeaderMap,
    if_range: Option<&str>,
    segment_id: u64,
    start_offset: u64,
    initial_end: u64,
    scheduler: &DynamicSegmentScheduler,
    file: &RandomAccessFile,
    control: &DownloadControl,
) -> Result<()> {
    let mut headers = base_headers.clone();
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    let range_val = format!("bytes={}-{}", start_offset, initial_end - 1);
    headers.insert(
        RANGE,
        HeaderValue::from_str(&range_val).map_err(|e| AdmError::Protocol(e.to_string()))?,
    );
    if let Some(validator) = if_range {
        if let Ok(hv) = HeaderValue::from_str(validator) {
            headers.insert(IF_RANGE, hv);
        }
    }

    let resp = tokio::select! {
        _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
        r = client.get(url).headers(headers).send() => r?,
    };
    let status = resp.status();
    if status == StatusCode::OK {
        if let Some(expected) = if_range {
            return Err(AdmError::ResourceModified {
                expected: expected.to_string(),
                actual: "200 OK (If-Range mismatch)".to_string(),
            });
        }
    }
    if status != StatusCode::PARTIAL_CONTENT {
        return Err(AdmError::HttpStatus {
            status: status.as_u16(),
            url: url.to_string(),
        });
    }

    let mut stream = resp.bytes_stream();
    loop {
        if control.is_cancelled() {
            return Err(AdmError::Cancelled);
        }
        let next_item = tokio::select! {
            _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
            item = stream.next() => item,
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
    output_path: PathBuf,
    url: String,
    probe: ProbeInfo,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    done_flag: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last_bytes = scheduler.snapshot().downloaded_bytes;
        let mut last_tick = Instant::now();
        while !done_flag.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let snap = scheduler.snapshot();
            let now = Instant::now();
            let dt = now.duration_since(last_tick).as_secs_f64().max(0.001);
            let delta = snap.downloaded_bytes.saturating_sub(last_bytes);
            let speed_bps = (delta as f64 / dt) as u64;
            last_bytes = snap.downloaded_bytes;
            last_tick = now;

            if let Some(tx) = &progress_tx {
                let _ = tx.send(ProgressEvent {
                    downloaded_bytes: snap.downloaded_bytes,
                    total_bytes: Some(snap.total_size),
                    speed_bps,
                    active_workers: snap.active_workers,
                    total_splits: snap.total_splits,
                    segments: snap.segments.clone(),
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
            let _ = save_checkpoint_atomic(&output_path, &cp);
        }
    })
}
