pub mod protocol;
mod segmented;
mod wire;

use std::sync::Arc;
use tokio::sync::broadcast;
use tokio::time::{timeout, Duration, Instant};
use tracing::{info, warn};
use url::Url;

use crate::auth::percent_decode_str;
use crate::conflict::{
    finalize_part_file, part_path_in_temp, precheck_disk_conflict_in_temp, PrecheckDecision,
};
use crate::error::{AdmError, Result};
use crate::pac::PacDirective;
use crate::probe::ProbeInfo;
use crate::rate_limiter::DownloadControl;
use crate::request::{DownloadRequest, DownloadSummary, ProgressEvent};
use crate::storage::{
    has_valid_resume_checkpoint_for_part, remove_checkpoint_for_part, RandomAccessFile,
};
use protocol::FtpControl;
pub use protocol::{FtpDataMode, FtpProxy};
use segmented::download_ftp_segmented;
use wire::percent_decode_path;
pub use wire::write_ftp_line;

/// Optional FTP download configuration (TLS root store, proxy failover list, data mode).
#[derive(Clone, Default)]
pub struct FtpOptions {
    pub tls_config: Option<Arc<rustls::ClientConfig>>,
    pub proxy_candidates: Vec<PacDirective>,
    pub data_mode: Option<FtpDataMode>,
}

#[derive(Clone)]
pub(super) struct FtpEndpoint {
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub tls_config: Option<Arc<rustls::ClientConfig>>,
    pub proxy: Option<FtpProxy>,
    pub data_mode: FtpDataMode,
    pub remote_path: String,
    pub username: String,
    pub password: String,
    pub stall_timeout: Duration,
    pub max_retries: u32,
}

pub fn is_ftp_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("ftp://") || lower.starts_with("ftps://")
}

/// Download an `ftp://` or `ftps://` resource with anonymous/authenticated login,
/// `SIZE`/`REST` checkpoint resume, Active/Passive transfer, proxy tunneling,
/// control connection reuse across segments, and two-tier Speed Limiter.
pub async fn download_ftp(
    req: DownloadRequest,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
) -> Result<DownloadSummary> {
    download_ftp_with_options(req, control, progress_tx, FtpOptions::default()).await
}

/// Download `ftp://` or `ftps://` with an optional custom `rustls::ClientConfig`.
pub async fn download_ftp_with_tls(
    req: DownloadRequest,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    tls_config: Option<Arc<rustls::ClientConfig>>,
) -> Result<DownloadSummary> {
    download_ftp_with_options(
        req,
        control,
        progress_tx,
        FtpOptions {
            tls_config,
            ..FtpOptions::default()
        },
    )
    .await
}

/// Download `ftp://` or `ftps://` with explicit proxy failover candidates, TLS config, and data mode.
pub async fn download_ftp_with_options(
    mut req: DownloadRequest,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    opts: FtpOptions,
) -> Result<DownloadSummary> {
    let started = Instant::now();
    let parsed = Url::parse(&req.url)?;
    let use_tls = parsed.scheme().eq_ignore_ascii_case("ftps");
    let host = parsed
        .host_str()
        .ok_or_else(|| AdmError::Protocol("FTP URL missing host".into()))?
        .trim_matches(['[', ']'])
        .to_string();
    let port = parsed.port().unwrap_or(21);
    let remote_path = percent_decode_path(parsed.path());

    // Resolve credentials priority: URL embedded userinfo (percent-decoded) > req.auth > anonymous.
    let (username, password) = if !parsed.username().is_empty() || parsed.password().is_some() {
        (
            percent_decode_str(parsed.username()),
            parsed.password().map(percent_decode_str).unwrap_or_default(),
        )
    } else if let Some(auth) = &req.auth {
        (auth.username.clone(), auth.password.clone())
    } else {
        ("anonymous".to_string(), "adm@example.com".to_string())
    };

    let data_mode = opts.data_mode.unwrap_or(req.ftp_mode);
    let stall_timeout = req.effective_stall_timeout();
    let candidates = if opts.proxy_candidates.is_empty() {
        vec![PacDirective::Direct]
    } else {
        opts.proxy_candidates
    };

    // Probe with proxy failover: try each candidate in order until control session logs in.
    let mut selected_ep: Option<Arc<FtpEndpoint>> = None;
    let mut probe_ctrl: Option<FtpControl> = None;
    let mut last_err: Option<AdmError> = None;

    for cand in candidates {
        let ftp_proxy = match cand {
            PacDirective::Direct => None,
            PacDirective::Proxy(ref url) => match FtpProxy::from_proxy_url(url) {
                Ok(p) => Some(p),
                Err(e) => {
                    warn!(proxy = %crate::proxy::redact_proxy_url(url), error = %e, "invalid FTP proxy candidate");
                    last_err = Some(e);
                    continue;
                }
            },
        };
        let ep = Arc::new(FtpEndpoint {
            host: host.clone(),
            port,
            use_tls,
            tls_config: opts.tls_config.clone(),
            proxy: ftp_proxy,
            data_mode,
            remote_path: remote_path.clone(),
            username: username.clone(),
            password: password.clone(),
            stall_timeout,
            max_retries: req.max_retries,
        });
        match connect_logged_in(&ep).await {
            Ok(ctrl) => {
                selected_ep = Some(ep);
                probe_ctrl = Some(ctrl);
                break;
            }
            Err(e) => {
                warn!(error = %e, "FTP control connect failed on proxy candidate, trying failover");
                last_err = Some(e);
            }
        }
    }

    let endpoint = selected_ep.ok_or_else(|| {
        last_err.unwrap_or_else(|| AdmError::Protocol("all FTP proxy candidates failed".into()))
    })?;
    let mut probe_ctrl = probe_ctrl.unwrap();

    let total_size = probe_ctrl.size(&endpoint.remote_path).await?;
    let supports_rest = probe_ctrl.rest(0).await.unwrap_or(false);

    info!(
        host = %endpoint.host,
        path = %endpoint.remote_path,
        tls = endpoint.use_tls,
        proxied = endpoint.proxy.is_some(),
        mode = ?endpoint.data_mode,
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
            probe_ctrl.quit().await;
            return Ok(DownloadSummary {
                final_url: req.url,
                output_path: target_path,
                total_bytes: 0,
                elapsed_ms: started.elapsed().as_millis() as u64,
                total_splits: 0,
                used_dynamic_segmentation: false,
                resumed_from_checkpoint: false,
                skipped: true,
                etag: None,
                last_modified: None,
            });
        }
        PrecheckDecision::AskConflict {
            target_path,
            part_path,
        } => {
            probe_ctrl.quit().await;
            return Err(AdmError::FileConflict {
                target: target_path,
                part_path,
            });
        }
        PrecheckDecision::Proceed { target_path } => req.output_path = target_path,
    }
    let part_path = part_path_in_temp(&req.output_path, req.effective_temp_dir());
    let probe_info = ProbeInfo {
        final_url: req.url.clone(),
        total_size,
        supports_range: supports_rest,
        etag: None,
        last_modified: None,
        content_type: None,
        suggested_filename: req
            .output_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download.bin")
            .to_string(),
        protocol: Some("FTP".to_string()),
    };

    match (supports_rest, total_size) {
        (true, Some(total)) if total > 0 => {
            download_ftp_segmented(
                req,
                endpoint,
                probe_ctrl,
                probe_info,
                total,
                part_path,
                control,
                progress_tx,
                started,
            )
            .await
        }
        (_, Some(0)) => {
            probe_ctrl.quit().await;
            {
                let file = RandomAccessFile::open_or_create(&part_path, Some(0), true)?;
                file.sync_all()?;
            }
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
                etag: None,
                last_modified: None,
            })
        }
        _ => {
            download_ftp_single(
                req,
                endpoint,
                probe_ctrl,
                total_size,
                part_path,
                control,
                progress_tx,
                started,
            )
            .await
        }
    }
}

pub(super) async fn connect_logged_in(ep: &FtpEndpoint) -> Result<FtpControl> {
    let mut ctrl = FtpControl::connect_with_options(
        &ep.host,
        ep.port,
        ep.use_tls,
        ep.tls_config.clone(),
        ep.proxy.clone(),
        ep.stall_timeout,
    )
    .await?;
    ctrl.login(&ep.username, &ep.password).await?;
    ctrl.set_binary().await?;
    Ok(ctrl)
}

#[allow(clippy::too_many_arguments)]
async fn download_ftp_single(
    req: DownloadRequest,
    ep: Arc<FtpEndpoint>,
    mut ctrl: FtpControl,
    total_size: Option<u64>,
    part_path: std::path::PathBuf,
    control: DownloadControl,
    progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    started: Instant,
) -> Result<DownloadSummary> {
    let mut data = ctrl
        .open_retr_stream_with_mode(&ep.remote_path, 0, ep.data_mode)
        .await?;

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
                    protocol_label: Some("FTP".to_string()),
                    probe_summary: Some("FTP single stream".to_string()),
                    trace_events: Vec::new(),
                });
            }
        }
    }

    drop(data);
    let _ = ctrl.finish_transfer().await;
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
