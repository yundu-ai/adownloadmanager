use bytes::Bytes;
use reqwest::header::HeaderMap;
use reqwest::{Certificate, Client, Method};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{Duration, Instant};
use tracing::info;
use url::Url;

use crate::conflict::{
    finalize_part_file, part_path_in_temp, precheck_disk_conflict_in_temp, PrecheckDecision,
};
use crate::error::{AdmError, Result};
use crate::ftp::{download_ftp_with_options, is_ftp_url, FtpOptions};
use crate::pac::PacDirective;
use crate::probe::{sanitize_filename, ProbeInfo};
use crate::proxy::session::{probe_with_failover, ClientTemplate, HttpTransport};
use crate::proxy::{
    apply_proxy_with_bypass, effective_bypass_list, select_proxy_candidates_for_url, ProxyConfig,
    ResolvedProxy,
};
pub use crate::rate_limiter::DownloadControl;
pub use crate::request::{DownloadRequest, DownloadSummary, ProgressEvent};
use crate::scheduler::DynamicSegmentScheduler;
use crate::single_stream::download_single_stream;
use crate::storage::{
    has_valid_resume_checkpoint_for_part, load_checkpoint_for_part, remove_checkpoint_for_part,
    save_checkpoint_atomic_for_part, DownloadCheckpoint, RandomAccessFile,
};
use crate::worker::{build_header_map, spawn_reporter, worker_loop, WorkerConfig};

pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// High-performance multi-connection download engine with dynamic work-stealing segmentation,
/// JS PAC multi-directive failover, per-protocol proxies, 407 proxy auth, and FTP upgrades.
pub struct DownloadEngine {
    client: Client,
    proxy_config: ProxyConfig,
    resolved_proxy: ResolvedProxy,
    bypass_list: Vec<String>,
    template: ClientTemplate,
    custom_client: bool,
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
        let template = ClientTemplate {
            user_agent: ua.to_string(),
            extra_root_certs: Vec::new(),
            dns_resolves: Vec::new(),
        };
        let (builder, resolved_proxy) =
            apply_proxy_with_bypass(template.base_builder(), proxy, bypass_list);
        let client = builder.build()?;
        let effective_bypass = effective_bypass_list(proxy, bypass_list);
        Ok(Self {
            client,
            proxy_config: proxy.clone(),
            resolved_proxy,
            bypass_list: effective_bypass,
            template,
            custom_client: false,
        })
    }

    pub fn with_client(client: Client) -> Self {
        Self {
            client,
            proxy_config: ProxyConfig::Direct,
            resolved_proxy: ResolvedProxy {
                url: None,
                source: "custom-client",
                pac_script: None,
                per_protocol: None,
            },
            bypass_list: Vec::new(),
            template: ClientTemplate {
                user_agent: DEFAULT_USER_AGENT.to_string(),
                extra_root_certs: Vec::new(),
                dns_resolves: Vec::new(),
            },
            custom_client: true,
        }
    }

    /// Add a trusted TLS root certificate (propagated to both the base client and proxy transports).
    pub fn with_root_certificate(mut self, cert: Certificate) -> Result<Self> {
        self.template.extra_root_certs.push(cert);
        self.rebuild_base_client()?;
        Ok(self)
    }

    /// Add a static DNS resolution override (propagated to direct & proxy failover transports).
    pub fn with_dns_resolve(
        mut self,
        domain: impl Into<String>,
        addr: SocketAddr,
    ) -> Result<Self> {
        self.template.dns_resolves.push((domain.into(), addr));
        self.rebuild_base_client()?;
        Ok(self)
    }

    fn rebuild_base_client(&mut self) -> Result<()> {
        if self.custom_client {
            return Ok(());
        }
        let (builder, _) = apply_proxy_with_bypass(
            self.template.base_builder(),
            &self.proxy_config,
            &self.bypass_list,
        );
        self.client = builder.build()?;
        Ok(())
    }

    pub fn resolved_proxy(&self) -> &ResolvedProxy {
        &self.resolved_proxy
    }

    pub fn bypass_list(&self) -> &[String] {
        &self.bypass_list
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
        let parsed_url = Url::parse(&req.url)?;
        let candidates = if self.custom_client && req.proxy_override.is_none() {
            vec![PacDirective::Direct]
        } else {
            select_proxy_candidates_for_url(
                &self.resolved_proxy,
                &self.bypass_list,
                &parsed_url,
                req.proxy_override.as_deref(),
            )
        };

        if is_ftp_url(&req.url) {
            return download_ftp_with_options(
                req,
                control,
                progress_tx,
                FtpOptions {
                    proxy_candidates: candidates,
                    ..FtpOptions::default()
                },
            )
            .await;
        }

        let started = Instant::now();
        let method = req.parsed_method()?;
        let body_bytes = req.body.as_ref().map(|b| Bytes::copy_from_slice(b));
        let stall_timeout = req.effective_stall_timeout();
        let extra_headers = build_header_map(&req.headers)?;

        let (transport, outcome) = probe_with_failover(
            &self.template,
            &self.client,
            self.custom_client,
            &candidates,
            &req.url,
            &method,
            body_bytes.as_ref(),
            &extra_headers,
            req.auth.as_ref(),
            stall_timeout,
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
        let initial_part_path = part_path_in_temp(&req.output_path, req.effective_temp_dir());
        let has_valid_checkpoint = req.resume
            && probe.supports_range
            && probe.total_size.is_some_and(|total| {
                has_valid_resume_checkpoint_for_part(
                    &initial_part_path,
                    total,
                    probe.etag.as_deref(),
                    probe.last_modified.as_deref(),
                )
            });
        match precheck_disk_conflict_in_temp(
            &req.output_path,
            req.effective_temp_dir(),
            req.conflict_policy,
            has_valid_checkpoint,
        )? {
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
                    &transport,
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
                let part_path = part_path_in_temp(&req.output_path, req.effective_temp_dir());
                {
                    let file = RandomAccessFile::open_or_create(&part_path, Some(0), true)?;
                    file.sync_all()?;
                }
                remove_checkpoint_for_part(&part_path);
                let finalized =
                    finalize_part_file(&part_path, &req.output_path, req.conflict_policy)?;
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
                download_single_stream(
                    &transport,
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
    ) -> Result<DownloadSummary> {
        let max_conns = req.max_connections.max(1);
        let part_path = part_path_in_temp(&req.output_path, req.effective_temp_dir());
        let mut resumed_from_checkpoint = false;

        let scheduler = if req.resume {
            if let Ok(Some(cp)) = load_checkpoint_for_part(&part_path) {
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
            etag: probe.etag,
            last_modified: probe.last_modified,
        })
    }
}
