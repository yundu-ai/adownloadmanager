//! Multi-connection segmented FTP transfer with per-worker control connection reuse.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{timeout, Duration, Instant};
use tracing::warn;

use super::protocol::FtpControl;
use super::{connect_logged_in, FtpEndpoint};
use crate::conflict::finalize_part_file;
use crate::error::{AdmError, Result};
use crate::probe::ProbeInfo;
use crate::rate_limiter::DownloadControl;
use crate::request::{DownloadRequest, DownloadSummary, ProgressEvent};
use crate::scheduler::DynamicSegmentScheduler;
use crate::storage::{
    load_checkpoint_for_part, remove_checkpoint_for_part, save_checkpoint_atomic_for_part,
    DownloadCheckpoint, RandomAccessFile,
};
use crate::worker::spawn_reporter;

#[allow(clippy::too_many_arguments)]
pub(super) async fn download_ftp_segmented(
    req: DownloadRequest,
    endpoint: Arc<FtpEndpoint>,
    probe_ctrl: FtpControl,
    probe: ProbeInfo,
    total_size: u64,
    part_path: std::path::PathBuf,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    started: Instant,
) -> Result<DownloadSummary> {
    let max_conns = req.max_connections.max(1);
    let mut resumed_from_checkpoint = false;

    let scheduler = if req.resume {
        if let Ok(Some(cp)) = load_checkpoint_for_part(&part_path) {
            if cp.total_size == total_size && part_path.exists() {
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

    let file =
        RandomAccessFile::open_or_create(&part_path, Some(total_size), !resumed_from_checkpoint)?;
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
    let mut handles = Vec::with_capacity(max_conns);
    let mut initial_ctrl = Some(probe_ctrl);
    for idx in 0..max_conns {
        // Hand the already-authenticated probe control session directly to worker 0
        // so total logins never exceed `max_connections` across arbitrarily many segments.
        let worker_ctrl = initial_ctrl.take();
        handles.push(tokio::spawn(ftp_worker_loop(
            idx,
            endpoint.clone(),
            worker_ctrl,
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
            Ok(Err(AdmError::Cancelled)) => {}
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
                control.cancel();
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(AdmError::Protocol(format!("FTP worker panicked: {e}")));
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
            etag: None,
            last_modified: None,
            segments: snap.segments,
        };
        let _ = save_checkpoint_atomic_for_part(&part_path, &cp);
        return Err(first_err.unwrap_or(AdmError::Cancelled));
    }

    file.sync_all()?;
    drop(file);
    remove_checkpoint_for_part(&part_path);
    let finalized = finalize_part_file(&part_path, &req.output_path, req.conflict_policy)?;

    if let Some(tx) = &progress_tx {
        let _ = tx.send(ProgressEvent {
            downloaded_bytes: total_size,
            total_bytes: Some(total_size),
            speed_bps: 0,
            active_workers: 0,
            total_splits: snap.total_splits,
            segments: snap.segments,
            segment_speeds: std::collections::HashMap::new(),
            protocol_label: Some("FTP".to_string()),
            probe_summary: Some("FTP REST segmented".to_string()),
            trace_events: scheduler.drain_trace_events(),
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
        etag: None,
        last_modified: None,
    })
}

async fn ftp_worker_loop(
    worker_idx: usize,
    ep: Arc<FtpEndpoint>,
    mut reused_ctrl: Option<FtpControl>,
    scheduler: Arc<DynamicSegmentScheduler>,
    file: RandomAccessFile,
    control: DownloadControl,
    work_notify: Arc<Notify>,
) -> Result<()> {
    let mut failures = 0u32;
    let res = loop {
        if control.is_cancelled() {
            break Err(AdmError::Cancelled);
        }
        let Some(lease) = scheduler.claim_or_steal() else {
            if !scheduler.has_unfinished_work() {
                work_notify.notify_waiters();
                break Ok(());
            }
            tokio::select! {
                _ = work_notify.notified() => continue,
                _ = control.cancelled_notified() => break Err(AdmError::Cancelled),
                _ = tokio::time::sleep(Duration::from_millis(80)) => continue,
            }
        };

        let mut ctrl = match reused_ctrl.take() {
            Some(c) => c,
            None => match connect_logged_in(&ep).await {
                Ok(c) => c,
                Err(e) => {
                    scheduler.release_on_error(lease.segment_id);
                    work_notify.notify_waiters();
                    if !scheduler.has_unfinished_work() {
                        break Ok(());
                    }
                    failures += 1;
                    warn!(worker = worker_idx, seg = lease.segment_id, attempt = failures, error = %e, "FTP connect error");
                    if failures > ep.max_retries {
                        break Err(AdmError::RetriesExhausted {
                            attempts: failures,
                            reason: e.to_string(),
                        });
                    }
                    tokio::time::sleep(Duration::from_millis(200 * failures as u64)).await;
                    continue;
                }
            },
        };

        match fetch_ftp_segment(
            &mut ctrl,
            &ep,
            lease.segment_id,
            lease.start_offset,
            &scheduler,
            &file,
            &control,
        )
        .await
        {
            Ok(can_reuse) => {
                if can_reuse {
                    reused_ctrl = Some(ctrl);
                }
                failures = 0;
                work_notify.notify_waiters();
            }
            Err(AdmError::Cancelled) => {
                scheduler.release_on_error(lease.segment_id);
                break Err(AdmError::Cancelled);
            }
            Err(e) => {
                scheduler.release_on_error(lease.segment_id);
                work_notify.notify_waiters();
                if !scheduler.has_unfinished_work() {
                    break Ok(());
                }
                failures += 1;
                warn!(worker = worker_idx, seg = lease.segment_id, attempt = failures, error = %e, "FTP segment error");
                if failures > ep.max_retries {
                    break Err(AdmError::RetriesExhausted {
                        attempts: failures,
                        reason: e.to_string(),
                    });
                }
                tokio::time::sleep(Duration::from_millis(200 * failures as u64)).await;
            }
        }
    };

    if let Some(mut ctrl) = reused_ctrl {
        ctrl.quit().await;
    }
    res
}

async fn fetch_ftp_segment(
    ctrl: &mut FtpControl,
    ep: &FtpEndpoint,
    segment_id: u64,
    start_offset: u64,
    scheduler: &DynamicSegmentScheduler,
    file: &RandomAccessFile,
    control: &DownloadControl,
) -> Result<bool> {
    let mut data = ctrl
        .open_retr_stream_with_mode(&ep.remote_path, start_offset, ep.data_mode)
        .await?;

    let mut buf = vec![0u8; 32 * 1024];
    loop {
        if control.is_cancelled() {
            return Err(AdmError::Cancelled);
        }
        let n = tokio::select! {
            _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
            res = timeout(ep.stall_timeout, data.read_chunk(&mut buf)) => {
                match res {
                    Ok(Ok(n)) => n,
                    Ok(Err(e)) => return Err(AdmError::Io(e)),
                    Err(_) => return Err(AdmError::Stalled {
                        segment_id,
                        timeout_ms: ep.stall_timeout.as_millis() as u64,
                    }),
                }
            }
        };
        if n == 0 {
            break;
        }
        tokio::select! {
            _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
            _ = control.acquire_rate(n) => {}
        }
        let Some(outcome) = scheduler.reserve_chunk(segment_id, n) else {
            drop(data);
            return Ok(ctrl.finish_transfer().await);
        };
        if outcome.accepted_bytes > 0 {
            if let Err(err) = file.write_all_at(outcome.write_offset, &buf[..outcome.accepted_bytes])
            {
                scheduler.cancel_reservation(segment_id);
                return Err(err);
            }
        }
        let finished = scheduler.confirm_chunk(segment_id, outcome.accepted_bytes);
        if outcome.segment_finished || finished {
            drop(data);
            return Ok(ctrl.finish_transfer().await);
        }
    }
    Err(AdmError::Protocol(format!(
        "premature EOF on FTP segment {segment_id}"
    )))
}
