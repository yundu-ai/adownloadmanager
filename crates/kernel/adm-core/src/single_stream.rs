//! Single-stream HTTP/HTTPS download execution (non-Range responses and single-use POST streams).

use bytes::Bytes;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT_ENCODING, RETRY_AFTER};
use reqwest::{Method, Response, StatusCode};
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio::time::{Duration, Instant};

use crate::conflict::{finalize_part_file, part_path_in_temp};
use crate::congestion::AdaptiveCongestionController;
use crate::cookie_jar::TaskCookieJar;
use crate::error::{AdmError, Result};
use crate::http_date::apply_file_mtime_from_http_date;
use crate::probe::{send_with_redirects_and_cookies, ProbeInfo};
use crate::proxy::session::HttpTransport;
use crate::rate_limiter::DownloadControl;
use crate::request::{DownloadRequest, DownloadSummary, ProgressEvent};
use crate::scheduler::{Segment, SegmentState};
use crate::storage::{remove_checkpoint_for_part, RandomAccessFile};

#[allow(clippy::too_many_arguments)]
pub(crate) async fn download_single_stream(
    transport: &HttpTransport,
    req: DownloadRequest,
    method: Method,
    body: Option<Bytes>,
    probe: ProbeInfo,
    existing_resp: Option<Response>,
    extra_headers: HeaderMap,
    stall_timeout: Duration,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    started: Instant,
    cookie_jar: Arc<TaskCookieJar>,
    congestion: Arc<AdaptiveCongestionController>,
) -> Result<DownloadSummary> {
    let resp = if let Some(r) = existing_resp {
        r
    } else {
        let mut headers = extra_headers;
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        loop {
            congestion.wait_if_backed_off(&control).await?;
            let (resolved_url, r) = send_with_redirects_and_cookies(
                &transport.client,
                &method,
                &probe.final_url,
                &headers,
                body.as_ref(),
                req.auth.as_ref(),
                transport.proxy_auth.as_ref(),
                transport.proxy_url_no_auth.as_deref(),
                Some(stall_timeout),
                Some(&cookie_jar),
            )
            .await?;
            if r.status() == StatusCode::TOO_MANY_REQUESTS {
                let ra = r
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                drop(r);
                congestion.on_rate_limited(ra.as_deref(), resolved_url.as_str())?;
                continue;
            }
            if !r.status().is_success() {
                return Err(AdmError::HttpStatus {
                    status: r.status().as_u16(),
                    url: resolved_url.to_string(),
                });
            }
            break r;
        }
    };

    let part_path = part_path_in_temp(&req.output_path, req.effective_temp_dir());
    let file = RandomAccessFile::open_or_create(&part_path, probe.total_size, true)?;
    let mut stream = resp.bytes_stream();
    let mut offset = 0u64;
    let mut last_tick = Instant::now();
    let mut last_bytes = 0u64;
    let mut stall_deadline = Instant::now() + stall_timeout;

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
                            segment_id: 0,
                            timeout_ms: stall_timeout.as_millis() as u64,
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
        stall_deadline = Instant::now() + stall_timeout;
        file.write_all_at(offset, &chunk)?;
        offset += chunk.len() as u64;

        if last_tick.elapsed() >= Duration::from_millis(250) {
            let dt = last_tick.elapsed().as_secs_f64().max(0.001);
            let speed = ((offset - last_bytes) as f64 / dt) as u64;
            last_bytes = offset;
            last_tick = Instant::now();
            if let Some(tx) = &progress_tx {
                let mut seg_speeds = std::collections::HashMap::new();
                seg_speeds.insert(1, speed);
                let _ = tx.send(ProgressEvent {
                    downloaded_bytes: offset,
                    total_bytes: probe.total_size,
                    speed_bps: speed,
                    active_workers: 1,
                    total_splits: 0,
                    segments: vec![Segment {
                        id: 1,
                        start: 0,
                        current: offset,
                        end: probe.total_size.unwrap_or(offset),
                        state: SegmentState::Active,
                        stolen_from: None,
                        worker_id: Some(1),
                    }],
                    segment_speeds: seg_speeds,
                    protocol_label: probe.protocol.clone(),
                    probe_summary: Some(probe.probe_summary()),
                    trace_events: Vec::new(),
                });
            }
        }
    }

    file.sync_all()?;
    drop(file);
    remove_checkpoint_for_part(&part_path);
    let finalized = finalize_part_file(&part_path, &req.output_path, req.conflict_policy)?;
    if !finalized.skipped && req.set_file_mtime_from_server {
        apply_file_mtime_from_http_date(&finalized.final_path, probe.last_modified.as_deref());
    }

    Ok(DownloadSummary {
        final_url: probe.final_url,
        output_path: finalized.final_path,
        total_bytes: offset,
        elapsed_ms: started.elapsed().as_millis() as u64,
        total_splits: 0,
        used_dynamic_segmentation: false,
        resumed_from_checkpoint: false,
        skipped: finalized.skipped,
        etag: probe.etag,
        last_modified: probe.last_modified,
    })
}
