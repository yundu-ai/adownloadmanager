use bytes::Bytes;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT_ENCODING};
use reqwest::{Client, Method, Response};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{Duration, Instant};
use tracing::info;

use crate::auth::send_with_auth;
use crate::conflict::{
    finalize_part_file, part_path_for, precheck_disk_conflict, PrecheckDecision,
};
use crate::error::{AdmError, Result};
use crate::probe::{probe_request, sanitize_filename, ProbeInfo};
use crate::proxy::{apply_proxy_with_bypass, ProxyConfig, ResolvedProxy};
pub use crate::rate_limiter::DownloadControl;
pub use crate::request::{DownloadRequest, DownloadSummary, ProgressEvent};
use crate::scheduler::DynamicSegmentScheduler;
use crate::storage::{
    has_valid_resume_checkpoint, load_checkpoint, remove_checkpoint, save_checkpoint_atomic,
    DownloadCheckpoint, RandomAccessFile,
};
use crate::worker::{build_header_map, spawn_reporter, worker_loop, WorkerConfig};

pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// High-performance multi-connection download engine with dynamic work-stealing segmentation.
pub struct DownloadEngine {
    client: Client,
    resolved_proxy: ResolvedProxy,
}

impl DownloadEngine {
    pub fn new() -> Result<Self> {
        Self::with_proxy(&ProxyConfig::System)
    }

    pub fn with_proxy(proxy: &ProxyConfig) -> Result<Self> {
        Self::with_proxy_and_ua(proxy, DEFAULT_USER_AGENT)
    }

    pub fn with_proxy_and_ua(proxy: &ProxyConfig, user_agent: &str) -> Result<Self> {
        Self::with_proxy_bypass_and_ua(proxy, &[], user_agent)
    }

    pub fn with_proxy_bypass_and_ua(
        proxy: &ProxyConfig,
        bypass_list: &[String],
        user_agent: &str,
    ) -> Result<Self> {
        let ua = if user_agent.trim().is_empty() {
            DEFAULT_USER_AGENT
        } else {
            user_agent.trim()
        };
        let builder = Client::builder()
            .pool_max_idle_per_host(32)
            .tcp_keepalive(Some(Duration::from_secs(30)))
            .connect_timeout(Duration::from_secs(20))
            .user_agent(ua);
        let (builder, resolved_proxy) = apply_proxy_with_bypass(builder, proxy, bypass_list);
        let client = builder.build()?;
        Ok(Self {
            client,
            resolved_proxy,
        })
    }

    pub fn with_client(client: Client) -> Self {
        Self {
            client,
            resolved_proxy: ResolvedProxy {
                url: None,
                source: "custom-client",
                pac_script: None,
            },
        }
    }

    pub fn resolved_proxy(&self) -> &ResolvedProxy {
        &self.resolved_proxy
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub async fn download(
        &self,
        mut req: DownloadRequest,
        control: DownloadControl,
        progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    ) -> Result<DownloadSummary> {
        if crate::ftp::is_ftp_url(&req.url) {
            return crate::ftp::download_ftp(req, control, progress_tx).await;
        }
        let started = Instant::now();
        let method = req.parsed_method()?;
        let body_bytes = req.body.as_ref().map(|b| Bytes::copy_from_slice(b));
        let stall_timeout = req.effective_stall_timeout();
        let extra_headers = build_header_map(&req.headers)?;

        let outcome = probe_request(
            &self.client,
            &req.url,
            &method,
            body_bytes.as_ref(),
            &extra_headers,
            req.auth.as_ref(),
            Some(stall_timeout),
        )
        .await?;
        let probe = outcome.info;

        if req.allow_probe_filename_override {
            let suggested = sanitize_filename(&probe.suggested_filename);
            if !suggested.is_empty() && suggested != "download.bin" {
                let parent = req.output_path.parent().unwrap_or_else(|| std::path::Path::new(""));
                req.output_path = parent.join(suggested);
            }
        }

        info!(
            url = %probe.final_url,
            method = %method,
            size = ?probe.total_size,
            range = probe.supports_range,
            filename = %probe.suggested_filename,
            "probe completed"
        );

        // Evaluate disk conflict policy AFTER probing resolves final filename and BEFORE fetching body bytes.
        let has_valid_checkpoint = req.resume
            && probe.supports_range
            && probe.total_size.is_some_and(|total| {
                has_valid_resume_checkpoint(
                    &req.output_path,
                    total,
                    probe.etag.as_deref(),
                    probe.last_modified.as_deref(),
                )
            });
        match precheck_disk_conflict(&req.output_path, req.conflict_policy, has_valid_checkpoint)? {
            PrecheckDecision::Skip { target_path } => {
                drop(outcome.single_stream_response);
                return Ok(DownloadSummary {
                    final_url: probe.final_url,
                    output_path: target_path,
                    total_bytes: 0,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    total_splits: 0,
                    used_dynamic_segmentation: false,
                    resumed_from_checkpoint: false,
                    skipped: true,
                    etag: probe.etag,
                    last_modified: probe.last_modified,
                });
            }
            PrecheckDecision::AskConflict { target_path, part_path } => {
                drop(outcome.single_stream_response);
                return Err(AdmError::FileConflict {
                    target: target_path,
                    part_path,
                });
            }
            PrecheckDecision::Proceed { target_path } => {
                req.output_path = target_path;
            }
        }

        match (probe.supports_range, probe.total_size) {
            (true, Some(total_size)) if total_size > 0 => {
                self.download_segmented(
                    req,
                    method,
                    body_bytes,
                    probe,
                    total_size,
                    extra_headers,
                    stall_timeout,
                    control,
                    progress_tx,
                    started,
                )
                .await
            }
            (_, Some(0)) => {
                let part_path = part_path_for(&req.output_path);
                {
                    let file = RandomAccessFile::open_or_create(&part_path, Some(0), true)?;
                    file.sync_all()?;
                }
                remove_checkpoint(&req.output_path);
                let finalized = finalize_part_file(&part_path, &req.output_path, req.conflict_policy)?;
                Ok(DownloadSummary {
                    final_url: probe.final_url,
                    output_path: finalized.final_path,
                    total_bytes: 0,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    total_splits: 0,
                    used_dynamic_segmentation: false,
                    resumed_from_checkpoint: false,
                    skipped: finalized.skipped,
                    etag: probe.etag,
                    last_modified: probe.last_modified,
                })
            }
            _ => {
                self.download_single_stream(
                    req,
                    method,
                    body_bytes,
                    probe,
                    outcome.single_stream_response,
                    extra_headers,
                    stall_timeout,
                    control,
                    progress_tx,
                    started,
                )
                .await
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_segmented(
        &self,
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
    ) -> Result<DownloadSummary> {
        let max_conns = req.max_connections.max(1);
        let part_path = part_path_for(&req.output_path);
        let mut resumed_from_checkpoint = false;

        let scheduler = if req.resume {
            if let Ok(Some(cp)) = load_checkpoint(&req.output_path) {
                let validator_ok = cp.total_size == total_size
                    && (cp.etag.is_none() || cp.etag == probe.etag)
                    && (cp.last_modified.is_none() || cp.last_modified == probe.last_modified);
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
            req.output_path.clone(),
            req.url.clone(),
            probe.clone(),
            progress_tx.clone(),
            reporter_done.clone(),
        );

        let work_notify = Arc::new(Notify::new());
        let worker_cfg = Arc::new(WorkerConfig {
            client: self.client.clone(),
            method,
            url: probe.final_url.clone(),
            base_headers: extra_headers,
            body,
            auth: req.auth.clone(),
            if_range: probe.if_range_validator().map(|s| s.to_string()),
            max_retries: req.max_retries,
            stall_timeout,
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
            let _ = save_checkpoint_atomic(&req.output_path, &cp);
            return Err(first_err.unwrap_or(AdmError::Cancelled));
        }

        file.sync_all()?;
        drop(file);
        remove_checkpoint(&req.output_path);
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
            etag: probe.etag,
            last_modified: probe.last_modified,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_single_stream(
        &self,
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
    ) -> Result<DownloadSummary> {
        let resp = if let Some(r) = existing_resp {
            r
        } else {
            let mut headers = extra_headers;
            headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
            let r = send_with_auth(
                &self.client,
                &method,
                &probe.final_url,
                &headers,
                body.as_ref(),
                req.auth.as_ref(),
                Some(stall_timeout),
            )
            .await?;
            if !r.status().is_success() {
                return Err(AdmError::HttpStatus {
                    status: r.status().as_u16(),
                    url: probe.final_url,
                });
            }
            r
        };

        let part_path = part_path_for(&req.output_path);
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
                        segments: vec![crate::scheduler::Segment {
                            id: 1,
                            start: 0,
                            current: offset,
                            end: probe.total_size.unwrap_or(offset),
                            state: crate::scheduler::SegmentState::Active,
                        }],
                        segment_speeds: seg_speeds,
                    });
                }
            }
        }

        file.sync_all()?;
        drop(file);
        remove_checkpoint(&req.output_path);
        let finalized = finalize_part_file(&part_path, &req.output_path, req.conflict_policy)?;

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
}
