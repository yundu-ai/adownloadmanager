//! Multi-connection dynamically segmented HTTP/HTTPS download orchestration.

use bytes::Bytes;
use reqwest::header::HeaderMap;
use reqwest::Method;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{Duration, Instant};
use tracing::info;

use crate::conflict::{finalize_part_file, part_path_in_temp};
use crate::congestion::AdaptiveCongestionController;
use crate::cookie_jar::TaskCookieJar;
use crate::error::{AdmError, Result};
use crate::http_date::apply_file_mtime_from_http_date;
use crate::probe::ProbeInfo;
use crate::proxy::session::HttpTransport;
use crate::rate_limiter::DownloadControl;
use crate::request::{DownloadRequest, DownloadSummary, ProgressEvent};
use crate::scheduler::DynamicSegmentScheduler;
use crate::storage::{
    checkpoint_matches_probe, load_checkpoint_for_part, remove_checkpoint_for_part,
    save_checkpoint_atomic_for_part, DownloadCheckpoint, RandomAccessFile,
};
use crate::worker::{spawn_reporter, worker_loop, WorkerConfig};

#[allow(clippy::too_many_arguments)]
pub(crate) async fn download_segmented(
    transport: &HttpTransport,
    req: DownloadRequest,
    method: Method,
    body: Option<Bytes>,
    probe: ProbeInfo,
    total_size: u64,
    extra_headers: HeaderMap,
    stall_timeout: Duration,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    started: Instant,
    cookie_jar: Arc<TaskCookieJar>,
    congestion: Arc<AdaptiveCongestionController>,
) -> Result<DownloadSummary> {
    let max_conns = req.max_connections.max(1);
    let part_path = part_path_in_temp(&req.output_path, req.effective_temp_dir());
    let mut resumed_from_checkpoint = false;

    let scheduler = if req.resume {
        if let Ok(Some(cp)) = load_checkpoint_for_part(&part_path) {
            let validator_ok = checkpoint_matches_probe(
                &cp,
                total_size,
                probe.etag.as_deref(),
                probe.last_modified.as_deref(),
                req.ignore_server_mtime_on_resume,
            );
            if validator_ok && part_path.exists() {
                info!(path = %part_path.display(), "resuming from valid checkpoint");
                resumed_from_checkpoint = true;
                Arc::new(DynamicSegmentScheduler::from_checkpoint(
                    total_size,
                    req.min_split_size,
                    cp.segments,
                ))
            } else {
                Arc::new(DynamicSegmentScheduler::new(total_size, req.min_split_size))
            }
        } else {
            Arc::new(DynamicSegmentScheduler::new(total_size, req.min_split_size))
        }
    } else {
        Arc::new(DynamicSegmentScheduler::new(total_size, req.min_split_size))
    };

    let file = RandomAccessFile::open_or_create(
        &part_path,
        Some(total_size),
        !resumed_from_checkpoint,
    )?;

    let reporter_done = Arc::new(AtomicBool::new(false));
    let reporter = spawn_reporter(
        scheduler.clone(),
        part_path.clone(),
        req.url.clone(),
        probe.clone(),
        progress_tx.clone(),
        reporter_done.clone(),
    );

    let work_notify = Arc::new(Notify::new());
    let worker_cfg = Arc::new(WorkerConfig {
        client: transport.client.clone(),
        method,
        url: probe.final_url.clone(),
        base_headers: extra_headers,
        body,
        auth: req.auth.clone(),
        proxy_auth: transport.proxy_auth.clone(),
        proxy_url_no_auth: transport.proxy_url_no_auth.clone(),
        if_range: probe
            .if_range_validator_with_options(req.ignore_server_mtime_on_resume)
            .map(|s| s.to_string()),
        max_retries: req.max_retries,
        stall_timeout,
        cookie_jar,
        congestion,
    });

    let mut handles = Vec::with_capacity(max_conns);
    for worker_idx in 0..max_conns {
        handles.push(tokio::spawn(worker_loop(
            worker_idx,
            worker_cfg.clone(),
            scheduler.clone(),
            file.clone(),
            control.clone(),
            work_notify.clone(),
        )));
    }

    let mut first_err: Option<AdmError> = None;
    for h in handles {
        match h.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
                control.cancel();
            }
            Err(join_err) => {
                if first_err.is_none() {
                    first_err = Some(AdmError::Protocol(format!("worker panicked: {join_err}")));
                }
                control.cancel();
            }
        }
    }

    reporter_done.store(true, Ordering::SeqCst);
    let _ = reporter.await;

    let snap = scheduler.snapshot();
    if first_err.is_some() || control.is_cancelled() || !scheduler.is_complete() {
        let cp = DownloadCheckpoint {
            version: 1,
            url: req.url,
            final_url: probe.final_url,
            total_size: snap.total_size,
            etag: probe.etag,
            last_modified: probe.last_modified,
            segments: snap.segments,
        };
        let _ = save_checkpoint_atomic_for_part(&part_path, &cp);
        return Err(first_err.unwrap_or(AdmError::Cancelled));
    }

    file.sync_all()?;
    drop(file);
    remove_checkpoint_for_part(&part_path);
    let finalized = finalize_part_file(&part_path, &req.output_path, req.conflict_policy)?;
    if !finalized.skipped && req.set_file_mtime_from_server {
        apply_file_mtime_from_http_date(&finalized.final_path, probe.last_modified.as_deref());
    }

    if let Some(tx) = &progress_tx {
        let mut final_traces = scheduler.drain_trace_events();
        final_traces.push("store  finalized part file atomically".to_string());
        let _ = tx.send(ProgressEvent {
            downloaded_bytes: total_size,
            total_bytes: Some(total_size),
            speed_bps: 0,
            active_workers: 0,
            total_splits: snap.total_splits,
            segments: snap.segments,
            segment_speeds: std::collections::HashMap::new(),
            protocol_label: probe.protocol.clone(),
            probe_summary: Some(probe.probe_summary()),
            trace_events: final_traces,
        });
    }

    Ok(DownloadSummary {
        final_url: probe.final_url,
        output_path: finalized.final_path,
        total_bytes: total_size,
        elapsed_ms: started.elapsed().as_millis() as u64,
        total_splits: snap.total_splits,
        used_dynamic_segmentation: true,
        resumed_from_checkpoint,
        skipped: finalized.skipped,
        etag: probe.etag,
        last_modified: probe.last_modified,
    })
}
