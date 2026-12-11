pub mod protocol;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{timeout, Duration, Instant};
use tracing::{info, warn};
use url::Url;

use crate::conflict::{
    finalize_part_file, part_path_in_temp, precheck_disk_conflict_in_temp, PrecheckDecision,
};
use crate::error::{AdmError, Result};
use crate::probe::ProbeInfo;
use crate::rate_limiter::DownloadControl;
use crate::request::{DownloadRequest, DownloadSummary, ProgressEvent};
use crate::scheduler::DynamicSegmentScheduler;
use crate::storage::{
    has_valid_resume_checkpoint_for_part, load_checkpoint_for_part, remove_checkpoint_for_part,
    save_checkpoint_atomic_for_part, DownloadCheckpoint, RandomAccessFile,
};
use crate::worker::spawn_reporter;
use protocol::{percent_decode_path, FtpControl};

#[derive(Clone)]
struct FtpEndpoint {
    host: String,
    port: u16,
    use_tls: bool,
    tls_config: Option<Arc<rustls::ClientConfig>>,
    remote_path: String,
    username: String,
    password: String,
    stall_timeout: Duration,
    max_retries: u32,
}

pub fn is_ftp_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("ftp://") || lower.starts_with("ftps://")
}

/// Download an `ftp://` or `ftps://` resource with anonymous/authenticated login,
/// `SIZE`/`REST` checkpoint resume, dynamic multi-connection segmentation, and two-tier Speed Limiter.
pub async fn download_ftp(
    req: DownloadRequest,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
) -> Result<DownloadSummary> {
    download_ftp_with_tls(req, control, progress_tx, None).await
}

/// Download `ftp://` or `ftps://` with an optional custom `rustls::ClientConfig`.
pub async fn download_ftp_with_tls(
    mut req: DownloadRequest,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    tls_config: Option<Arc<rustls::ClientConfig>>,
) -> Result<DownloadSummary> {
    let started = Instant::now();
    let parsed = Url::parse(&req.url)?;
    let use_tls = parsed.scheme().eq_ignore_ascii_case("ftps");
    let host = parsed
        .host_str()
        .ok_or_else(|| AdmError::Protocol("FTP URL missing host".into()))?
        .to_string();
    let port = parsed.port().unwrap_or(21);
    let remote_path = percent_decode_path(parsed.path());

    // Resolve credentials priority: URL embedded userinfo > req.auth (SiteLogin) > anonymous.
    let (username, password) = if !parsed.username().is_empty() {
        (
            parsed.username().to_string(),
            parsed.password().unwrap_or("").to_string(),
        )
    } else if let Some(auth) = &req.auth {
        (auth.username.clone(), auth.password.clone())
    } else {
        ("anonymous".to_string(), "adm@example.com".to_string())
    };

    let stall_timeout = req.effective_stall_timeout();
    let endpoint = Arc::new(FtpEndpoint {
        host,
        port,
        use_tls,
        tls_config,
        remote_path,
        username,
        password,
        stall_timeout,
        max_retries: req.max_retries,
    });

    // Probe file size and REST resume support via initial FTP control connection.
    let mut probe_ctrl = connect_logged_in(&endpoint).await?;
    let total_size = probe_ctrl.size(&endpoint.remote_path).await?;
    let supports_rest = probe_ctrl.rest(0).await.unwrap_or(false);
    probe_ctrl.quit().await;

    info!(
        host = %endpoint.host,
        path = %endpoint.remote_path,
        tls = endpoint.use_tls,
        size = ?total_size,
        supports_rest,
        "FTP probe completed"
    );

    let initial_part = part_path_in_temp(&req.output_path, req.effective_temp_dir());
    let has_valid_cp = req.resume
        && supports_rest
        && total_size
            .is_some_and(|t| has_valid_resume_checkpoint_for_part(&initial_part, t, None, None));
    match precheck_disk_conflict_in_temp(
        &req.output_path,
        req.effective_temp_dir(),
        req.conflict_policy,
        has_valid_cp,
    )? {
        PrecheckDecision::Skip { target_path } => {
            return Ok(DownloadSummary {
                final_url: req.url, output_path: target_path, total_bytes: 0,
                elapsed_ms: started.elapsed().as_millis() as u64, total_splits: 0,
                used_dynamic_segmentation: false, resumed_from_checkpoint: false, skipped: true,
                etag: None, last_modified: None,
            });
        }
        PrecheckDecision::AskConflict { target_path, part_path } => {
            return Err(AdmError::FileConflict { target: target_path, part_path });
        }
        PrecheckDecision::Proceed { target_path } => req.output_path = target_path,
    }
    let part_path = part_path_in_temp(&req.output_path, req.effective_temp_dir());
    let probe_info = ProbeInfo {
        final_url: req.url.clone(), total_size, supports_range: supports_rest,
        etag: None, last_modified: None, content_type: None,
        suggested_filename: req.output_path.file_name().and_then(|n| n.to_str()).unwrap_or("download.bin").to_string(),
    };

    match (supports_rest, total_size) {
        (true, Some(total)) if total > 0 => {
            download_ftp_segmented(req, endpoint, probe_info, total, part_path, control, progress_tx, started).await
        }
        (_, Some(0)) => {
            RandomAccessFile::open_or_create(&part_path, Some(0), true)?.sync_all()?;
            remove_checkpoint_for_part(&part_path);
            let finalized = finalize_part_file(&part_path, &req.output_path, req.conflict_policy)?;
            Ok(DownloadSummary {
                final_url: req.url,
                output_path: finalized.final_path,
                total_bytes: 0,
                elapsed_ms: started.elapsed().as_millis() as u64,
                total_splits: 0,
                used_dynamic_segmentation: false,
                resumed_from_checkpoint: false,
                skipped: finalized.skipped,
                etag: None, last_modified: None,
            })
        }
        _ => download_ftp_single(req, endpoint, total_size, part_path, control, progress_tx, started).await,
    }
}

#[allow(clippy::too_many_arguments)]
async fn download_ftp_segmented(
    req: DownloadRequest,
    endpoint: Arc<FtpEndpoint>,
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

    let file = RandomAccessFile::open_or_create(&part_path, Some(total_size), !resumed_from_checkpoint)?;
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
    for idx in 0..max_conns {
        handles.push(tokio::spawn(ftp_worker_loop(
            idx,
            endpoint.clone(),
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
        etag: None, last_modified: None,
    })
}

async fn ftp_worker_loop(
    worker_idx: usize,
    ep: Arc<FtpEndpoint>,
    scheduler: Arc<DynamicSegmentScheduler>,
    file: RandomAccessFile,
    control: DownloadControl,
    work_notify: Arc<Notify>,
) -> Result<()> {
    let mut failures = 0u32;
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
                _ = tokio::time::sleep(Duration::from_millis(80)) => continue,
            }
        };

        match fetch_ftp_segment(&ep, lease.segment_id, lease.start_offset, &scheduler, &file, &control).await {
            Ok(()) => {
                failures = 0;
                work_notify.notify_waiters();
            }
            Err(AdmError::Cancelled) => {
                scheduler.release_on_error(lease.segment_id);
                return Err(AdmError::Cancelled);
            }
            Err(e) => {
                scheduler.release_on_error(lease.segment_id);
                work_notify.notify_waiters();
                if !scheduler.has_unfinished_work() {
                    return Ok(());
                }
                failures += 1;
                warn!(worker = worker_idx, seg = lease.segment_id, attempt = failures, error = %e, "FTP segment error");
                if failures > ep.max_retries {
                    return Err(AdmError::RetriesExhausted {
                        attempts: failures,
                        reason: e.to_string(),
                    });
                }
                tokio::time::sleep(Duration::from_millis(200 * failures as u64)).await;
            }
        }
    }
}

async fn connect_logged_in(ep: &FtpEndpoint) -> Result<FtpControl> {
    let mut ctrl = FtpControl::connect_with_tls(
        &ep.host,
        ep.port,
        ep.use_tls,
        ep.tls_config.clone(),
        ep.stall_timeout,
    )
    .await?;
    ctrl.login(&ep.username, &ep.password).await?;
    ctrl.set_binary().await?;
    Ok(ctrl)
}

async fn fetch_ftp_segment(
    ep: &FtpEndpoint,
    segment_id: u64,
    start_offset: u64,
    scheduler: &DynamicSegmentScheduler,
    file: &RandomAccessFile,
    control: &DownloadControl,
) -> Result<()> {
    let mut ctrl = connect_logged_in(ep).await?;
    let mut data = ctrl.open_retr_stream(&ep.remote_path, start_offset).await?;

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
        let Some(outcome) = scheduler.commit_chunk(segment_id, n) else {
            return Ok(());
        };
        if outcome.accepted_bytes > 0 {
            file.write_all_at(outcome.write_offset, &buf[..outcome.accepted_bytes])?;
        }
        if outcome.segment_finished {
            drop(data);
            return Ok(());
        }
    }
    Err(AdmError::Protocol(format!("premature EOF on FTP segment {segment_id}")))
}

async fn download_ftp_single(
    req: DownloadRequest,
    ep: Arc<FtpEndpoint>,
    total_size: Option<u64>,
    part_path: std::path::PathBuf,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    started: Instant,
) -> Result<DownloadSummary> {
    let mut ctrl = connect_logged_in(&ep).await?;
    let mut data = ctrl.open_retr_stream(&ep.remote_path, 0).await?;

    let file = RandomAccessFile::open_or_create(&part_path, total_size, true)?;
    let mut buf = vec![0u8; 32 * 1024];
    let mut offset = 0u64;
    let mut last_tick = Instant::now();
    let mut last_bytes = 0u64;

    loop {
        if control.is_cancelled() {
            return Err(AdmError::Cancelled);
        }
        let n = tokio::select! {
            _ = control.cancelled_notified() => return Err(AdmError::Cancelled),
            r = timeout(ep.stall_timeout, data.read_chunk(&mut buf)) => {
                match r {
                    Ok(Ok(n)) => n,
                    Ok(Err(e)) => return Err(AdmError::Io(e)),
                    Err(_) => return Err(AdmError::Stalled {
                        segment_id: 0,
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
        file.write_all_at(offset, &buf[..n])?;
        offset += n as u64;
        if last_tick.elapsed() >= Duration::from_millis(250) {
            let dt = last_tick.elapsed().as_secs_f64().max(0.001);
            let speed = ((offset - last_bytes) as f64 / dt) as u64;
            last_bytes = offset;
            last_tick = Instant::now();
            if let Some(tx) = &progress_tx {
                let _ = tx.send(ProgressEvent {
                    downloaded_bytes: offset,
                    total_bytes: total_size,
                    speed_bps: speed,
                    active_workers: 1,
                    total_splits: 0,
                    segments: vec![],
                    segment_speeds: std::collections::HashMap::new(),
                });
            }
        }
    }

    drop(data);
    ctrl.quit().await;
    file.sync_all()?;
    drop(file);
    remove_checkpoint_for_part(&part_path);
    let finalized = finalize_part_file(&part_path, &req.output_path, req.conflict_policy)?;
    Ok(DownloadSummary {
        final_url: req.url,
        output_path: finalized.final_path,
        total_bytes: offset,
        elapsed_ms: started.elapsed().as_millis() as u64,
        total_splits: 0,
        used_dynamic_segmentation: false,
        resumed_from_checkpoint: false,
        skipped: finalized.skipped,
        etag: None, last_modified: None,
    })
}
