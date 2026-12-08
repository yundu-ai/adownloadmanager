use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT_ENCODING};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::time::{Duration, Instant};
use tracing::info;

use crate::error::{AdmError, Result};
use crate::probe::{probe_url, ProbeInfo};
use crate::proxy::{apply_proxy, ProxyConfig, ResolvedProxy};
use crate::rate_limiter::TokenBucketLimiter;
use crate::scheduler::{DynamicSegmentScheduler, Segment};
use crate::storage::{
    load_checkpoint, remove_checkpoint, save_checkpoint_atomic, DownloadCheckpoint,
    RandomAccessFile,
};
use crate::worker::{build_header_map, worker_loop};

/// Configuration for a single download task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadRequest {
    pub url: String,
    pub output_path: PathBuf,
    #[serde(default = "default_connections")]
    pub max_connections: usize,
    #[serde(default = "default_min_split_size")]
    pub min_split_size: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default)]
    pub speed_limit_bps: Option<u64>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default = "default_resume")]
    pub resume: bool,
}

fn default_connections() -> usize {
    8
}
fn default_min_split_size() -> u64 {
    512 * 1024
}
fn default_max_retries() -> u32 {
    5
}
fn default_resume() -> bool {
    true
}

impl DownloadRequest {
    pub fn new(url: impl Into<String>, output_path: impl Into<PathBuf>) -> Self {
        Self {
            url: url.into(),
            output_path: output_path.into(),
            max_connections: default_connections(),
            min_split_size: default_min_split_size(),
            max_retries: default_max_retries(),
            speed_limit_bps: None,
            headers: HashMap::new(),
            resume: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub active_workers: usize,
    pub total_splits: u64,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadSummary {
    pub final_url: String,
    pub output_path: PathBuf,
    pub total_bytes: u64,
    pub elapsed_ms: u64,
    pub total_splits: u64,
    pub used_dynamic_segmentation: bool,
    pub resumed_from_checkpoint: bool,
}

#[derive(Clone)]
pub struct DownloadControl {
    cancelled: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    limiter: TokenBucketLimiter,
}

impl DownloadControl {
    pub fn new(speed_limit_bps: Option<u64>) -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
            limiter: TokenBucketLimiter::new(speed_limit_bps),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.cancel_notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub async fn set_speed_limit(&self, rate_bps: Option<u64>) {
        self.limiter.set_rate(rate_bps).await;
    }

    pub(crate) async fn acquire_rate(&self, bytes: usize) {
        self.limiter.acquire(bytes).await;
    }

    pub(crate) fn cancelled_notified(&self) -> tokio::sync::futures::Notified<'_> {
        self.cancel_notify.notified()
    }
}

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
        let (builder, resolved_proxy) = apply_proxy(builder, proxy);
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
        req: DownloadRequest,
        control: DownloadControl,
        progress_tx: Option<broadcast::Sender<ProgressEvent>>,
    ) -> Result<DownloadSummary> {
        let started = Instant::now();
        let extra_headers = build_header_map(&req.headers)?;
        let probe = probe_url(&self.client, &req.url, &extra_headers).await?;

        info!(
            url = %probe.final_url,
            size = ?probe.total_size,
            range = probe.supports_range,
            filename = %probe.suggested_filename,
            "probe completed"
        );

        match (probe.supports_range, probe.total_size) {
            (true, Some(total_size)) if total_size > 0 => {
                self.download_segmented(
                    req,
                    probe,
                    total_size,
                    extra_headers,
                    control,
                    progress_tx,
                    started,
                )
                .await
            }
            (_, Some(0)) => {
                let _ = RandomAccessFile::open_or_create(&req.output_path, Some(0), true)?;
                remove_checkpoint(&req.output_path);
                Ok(DownloadSummary {
                    final_url: probe.final_url,
                    output_path: req.output_path,
                    total_bytes: 0,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    total_splits: 0,
                    used_dynamic_segmentation: false,
                    resumed_from_checkpoint: false,
                })
            }
            _ => {
                self.download_single_stream(req, probe, extra_headers, control, progress_tx, started)
                    .await
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_segmented(
        &self,
        req: DownloadRequest,
        probe: ProbeInfo,
        total_size: u64,
        extra_headers: HeaderMap,
        control: DownloadControl,
        progress_tx: Option<broadcast::Sender<ProgressEvent>>,
        started: Instant,
    ) -> Result<DownloadSummary> {
        let max_conns = req.max_connections.max(1);
        let mut resumed_from_checkpoint = false;

        let scheduler = if req.resume {
            if let Ok(Some(cp)) = load_checkpoint(&req.output_path) {
                let validator_ok = cp.total_size == total_size
                    && (cp.etag.is_none() || cp.etag == probe.etag)
                    && (cp.last_modified.is_none() || cp.last_modified == probe.last_modified);
                if validator_ok && req.output_path.exists() {
                    info!(path = %req.output_path.display(), "resuming from valid checkpoint");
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
            &req.output_path,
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
        let if_range = probe.if_range_validator().map(|s| s.to_string());
        let mut handles = Vec::with_capacity(max_conns);

        for worker_idx in 0..max_conns {
            handles.push(tokio::spawn(worker_loop(
                worker_idx,
                self.client.clone(),
                probe.final_url.clone(),
                extra_headers.clone(),
                if_range.clone(),
                scheduler.clone(),
                file.clone(),
                control.clone(),
                work_notify.clone(),
                req.max_retries,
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
        remove_checkpoint(&req.output_path);

        if let Some(tx) = &progress_tx {
            let _ = tx.send(ProgressEvent {
                downloaded_bytes: total_size,
                total_bytes: Some(total_size),
                speed_bps: 0,
                active_workers: 0,
                total_splits: snap.total_splits,
                segments: snap.segments,
            });
        }

        Ok(DownloadSummary {
            final_url: probe.final_url,
            output_path: req.output_path,
            total_bytes: total_size,
            elapsed_ms: started.elapsed().as_millis() as u64,
            total_splits: snap.total_splits,
            used_dynamic_segmentation: true,
            resumed_from_checkpoint,
        })
    }

    async fn download_single_stream(
        &self,
        req: DownloadRequest,
        probe: ProbeInfo,
        extra_headers: HeaderMap,
        control: DownloadControl,
        progress_tx: Option<broadcast::Sender<ProgressEvent>>,
        started: Instant,
    ) -> Result<DownloadSummary> {
        let mut headers = extra_headers;
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));

        let resp = self.client.get(&probe.final_url).headers(headers).send().await?;
        if !resp.status().is_success() {
            return Err(AdmError::HttpStatus {
                status: resp.status().as_u16(),
                url: probe.final_url,
            });
        }

        let file = RandomAccessFile::open_or_create(&req.output_path, probe.total_size, true)?;
        let mut stream = resp.bytes_stream();
        let mut offset = 0u64;
        let mut last_tick = Instant::now();
        let mut last_bytes = 0u64;

        while let Some(item) = stream.next().await {
            if control.is_cancelled() {
                return Err(AdmError::Cancelled);
            }
            let chunk = item?;
            control.acquire_rate(chunk.len()).await;
            file.write_all_at(offset, &chunk)?;
            offset += chunk.len() as u64;

            if last_tick.elapsed() >= Duration::from_millis(250) {
                let dt = last_tick.elapsed().as_secs_f64().max(0.001);
                let speed = ((offset - last_bytes) as f64 / dt) as u64;
                last_bytes = offset;
                last_tick = Instant::now();
                if let Some(tx) = &progress_tx {
                    let _ = tx.send(ProgressEvent {
                        downloaded_bytes: offset,
                        total_bytes: probe.total_size,
                        speed_bps: speed,
                        active_workers: 1,
                        total_splits: 0,
                        segments: vec![],
                    });
                }
            }
        }

        file.sync_all()?;
        remove_checkpoint(&req.output_path);

        Ok(DownloadSummary {
            final_url: probe.final_url,
            output_path: req.output_path,
            total_bytes: offset,
            elapsed_ms: started.elapsed().as_millis() as u64,
            total_splits: 0,
            used_dynamic_segmentation: false,
            resumed_from_checkpoint: false,
        })
    }
}

fn spawn_reporter(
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
