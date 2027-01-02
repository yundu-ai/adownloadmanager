pub mod dispatch;
mod duplicates;
pub mod execution;
pub mod grabber;
pub mod offers;
pub mod plugins;
pub mod publish;
pub mod queues;
mod settings_history;
pub mod subtitles;
pub mod tasks;
pub mod tools;

pub use execution::{post_process, retry};
pub use offers::title;
pub use queues::{clock, queue, quota, scheduler, sync as sync_queue};
pub(crate) use execution::{media_worker, refresh, spawn, spawn_media, workers};
pub(crate) use offers::{finalize as offer_finalize, media as offer_media, prefetch};
pub(crate) use queues::power;
pub(crate) use tasks::{ops as task_ops, relocate, routing, temp_paths};

use adm_core::{DownloadControl, DownloadEngine, ProxyConfig, ResolvedProxy, TokenBucketLimiter};
use adm_ipc::{
    filter_non_sensitive_headers, ConflictPolicy, Envelope, MediaSelectionDto,
    QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType, SubtitleAttachmentsConfigDto,
    TaskStatusDto,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, DEFAULT_MAX_RETRIES, DEFAULT_RETRY_INTERVAL_SECS,
    DEFAULT_SYNC_INTERVAL_MINS, MAIN_QUEUE_ID, REDACTED_SECRET,
};
use adm_media::{MediaDownloader, RemuxBackend};
use adm_platform::tools::{ExternalToolRunner, RealExternalToolRunner};
use adm_platform::{OsPlatform, RealOsPlatform};
use adm_store::{AppSettings, TaskStore, MAIN_QUEUE_NAME};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use tracing::warn;

use routing::proxy_config_from_settings;
pub use title::is_media_manifest_url;
pub(crate) use title::infer_name_from_url;

pub struct TaskEntry {
    pub status: TaskStatusDto,
    pub headers: HashMap<String, String>,
    pub method: String,
    pub post_body_b64: Option<String>,
    pub proxy_override: Option<String>,
    pub max_connections: usize,
    pub explicit_max_connections: Option<usize>,
    pub speed_limit_bps: Option<u64>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub explicit_filename: bool,
    pub remux_backend: RemuxBackend,
    pub media_selection: Option<MediaSelectionDto>,
    pub subtitle_attachments: Option<SubtitleAttachmentsConfigDto>,
    pub open_publish_draft_on_complete: bool,
    pub server_last_modified: Option<String>,
    pub server_etag: Option<String>,
    pub next_retry_at: Option<tokio::time::Instant>,
    pub created_at: i64,
    pub launch_id: u64,
    pub quota_exempt: Arc<AtomicBool>,
    pub live_bytes: Arc<AtomicU64>,
    pub control: Option<DownloadControl>,
    pub media_cancel: Option<Arc<AtomicBool>>,
    pub abort_handles: Vec<tokio::task::AbortHandle>,
}

#[derive(Clone)]
pub struct DownloadManager {
    pub(crate) engine: Arc<RwLock<Arc<DownloadEngine>>>,
    pub(crate) media: Arc<RwLock<Arc<MediaDownloader>>>,
    pub(crate) global_limiter: TokenBucketLimiter,
    pub(crate) settings: Arc<RwLock<AppSettings>>,
    platform: Arc<dyn OsPlatform>,
    pub(crate) tool_runner: Arc<std::sync::RwLock<Arc<dyn ExternalToolRunner>>>,
    pub(crate) data_dir: Arc<std::sync::RwLock<PathBuf>>,
    pub(crate) platform_target_override: Arc<std::sync::Mutex<Option<(String, String)>>>,
    pub(crate) publish_state: Arc<publish::PublishRuntimeState>,
    pub(crate) plugins: Arc<adm_plugin::PluginRegistry>,
    pub(crate) store: TaskStore,
    pub(crate) auth_token: String,
    pub(crate) ws_port: u16,
    pub(crate) queues: Arc<RwLock<HashMap<String, QueueDto>>>,
    pub(crate) tasks: Arc<RwLock<HashMap<String, TaskEntry>>>,
    pub(crate) pending_offers: Arc<RwLock<HashMap<String, offers::PendingOffer>>>,
    pub(crate) pending_duplicates: Arc<RwLock<HashMap<String, duplicates::PendingDuplicate>>>,
    pub(crate) grabber_projects: Arc<RwLock<HashMap<String, grabber::GrabberEntry>>>,
    pub(crate) grabber_host_cookies: Arc<RwLock<HashMap<String, String>>>,
    pub(crate) pending_mirrors: Arc<tokio::sync::Mutex<HashMap<String, grabber::finalize::PendingMirrorBatch>>>,
    pub(crate) active_refresh: Arc<RwLock<Option<refresh::AddressRefreshSession>>>,
    pub(crate) clock: Arc<std::sync::RwLock<Arc<dyn scheduler::Clock>>>,
    pub(crate) schedule_last_fired: Arc<std::sync::Mutex<HashMap<String, i64>>>,
    pub(crate) sync_last_run: Arc<std::sync::Mutex<HashMap<String, i64>>>,
    pub(crate) last_scheduled_wake: Arc<std::sync::Mutex<Option<i64>>>,
    pub(crate) pending_power_actions: Arc<std::sync::Mutex<HashMap<String, power::PendingPowerAction>>>,
    pub(crate) power_countdown_secs: Arc<AtomicU64>,
    pub(crate) live_overrides: Arc<std::sync::Mutex<media_worker::LiveRecordingOverrides>>,
    pub(crate) quota: quota::QuotaState,
    pub(crate) prefetch_overrides: Arc<std::sync::Mutex<prefetch::PrefetchOverrides>>,
    pub(crate) shutdown_notify: Arc<tokio::sync::Notify>,
    gui_clients: Arc<AtomicUsize>,
    ws_listening: Arc<AtomicBool>,
    pub(crate) events_tx: broadcast::Sender<Envelope>,
    seq_gen: Arc<AtomicU64>,
}

impl DownloadManager {
    pub fn new(
        download_dir: PathBuf,
        auth_token: String,
        ws_port: u16,
        store: TaskStore,
    ) -> adm_core::Result<Self> {
        Self::with_platform(download_dir, auth_token, ws_port, store, Arc::new(RealOsPlatform))
    }

    pub fn with_platform(
        download_dir: PathBuf,
        auth_token: String,
        ws_port: u16,
        store: TaskStore,
        platform: Arc<dyn OsPlatform>,
    ) -> adm_core::Result<Self> {
        let mut settings = match store.load_saved_settings() {
            Ok(Some(saved)) => saved,
            _ => AppSettings {
                download_dir: download_dir.display().to_string(),
                ..AppSettings::default()
            },
        };
        if settings.download_dir.trim().is_empty() {
            settings.download_dir = download_dir.display().to_string();
        }
        settings_history::initialize_download_history(&store, &mut settings);
        std::fs::create_dir_all(&settings.download_dir)?;

        let proxy = proxy_config_from_settings(&settings);
        let engine = Arc::new(DownloadEngine::with_proxy_bypass_and_ua(
            &proxy,
            &settings.proxy_bypass_list,
            &settings.default_user_agent,
        )?);
        let global_rate = (settings.global_speed_limit_kbps > 0)
            .then_some(settings.global_speed_limit_kbps * 1024);
        let global_limiter =
            TokenBucketLimiter::with_enabled(global_rate, settings.speed_limiter_enabled);
        let media = Arc::new(MediaDownloader::with_global_limiter(
            engine.client().clone(),
            global_limiter.clone(),
        ));
        let (events_tx, _) = broadcast::channel(256);
        let _ = store.recover_interrupted_tasks();
        let _ = store.recover_interrupted_publish_tasks();
        let mut initial_queues = HashMap::new();
        for q in store.list_queues().unwrap_or_default() {
            initial_queues.insert(
                q.queue_id.clone(),
                QueueDto {
                    queue_id: q.queue_id, name: q.name, queue_type: q.queue_type,
                    max_concurrent: q.max_concurrent.max(1), running: q.running,
                    sync_interval_mins: q.sync_interval_mins,
                    retry_interval_secs: q.retry_interval_secs, max_retries: q.max_retries,
                    schedule: q.schedule, completion_action: q.completion_action,
                    completion_command: q.completion_command, force_shutdown: q.force_shutdown,
                },
            );
        }
        initial_queues
            .entry(MAIN_QUEUE_ID.to_string())
            .or_insert_with(|| QueueDto {
                queue_id: MAIN_QUEUE_ID.to_string(),
                name: MAIN_QUEUE_NAME.to_string(),
                queue_type: QueueType::Download,
                max_concurrent: DEFAULT_MAIN_QUEUE_MAX_CONCURRENT,
                running: true,
                sync_interval_mins: DEFAULT_SYNC_INTERVAL_MINS,
                retry_interval_secs: DEFAULT_RETRY_INTERVAL_SECS,
                max_retries: DEFAULT_MAX_RETRIES,
                schedule: QueueScheduleDto::default(),
                completion_action: QueueCompletionAction::None,
                completion_command: None,
                force_shutdown: false,
            });

        let mut initial = HashMap::new();
        if let Ok(rows) = store.list_tasks() {
            for r in rows {
                let safe_headers = filter_non_sensitive_headers(&r.headers);
                let dto = TaskStatusDto {
                    task_id: r.task_id.clone(),
                    url: r.url.clone(),
                    filename: r.filename.clone(),
                    output_path: r.output_path.clone(),
                    category: r.category.clone(),
                    queue_id: r.queue_id.clone(),
                    queue_order: r.queue_order,
                    task_kind: r.task_kind.clone(),
                    downloaded_bytes: r.downloaded_bytes,
                    total_bytes: r.total_bytes,
                    speed_bps: 0,
                    active_workers: 0,
                    total_splits: r.total_splits,
                    status: r.status.clone(),
                    speed_limit_bps: r.speed_limit_bps,
                    completion_action: r.completion_action,
                    created_at: r.created_at,
                    last_attempt_at: r.last_attempt_at,
                    retry_count: r.retry_count,
                    ignore_quota: r.ignore_quota,
                    force_sync_without_validator: r.force_sync_without_validator,
                    is_live_recording: r.is_live_recording,
                    recorded_duration_secs: r.recorded_duration_secs,
                    server_last_modified: r.server_last_modified.clone(),
                    referer: r.referer.clone().or_else(|| {
                        r.headers
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                            .map(|(_, v)| v.clone())
                    }),
                    description: r.description.clone(),
                    expected_checksum: r.expected_checksum.clone(),
                    actual_checksum: r.actual_checksum.clone(),
                    checksum_status: r.checksum_status.clone(),
                    post_process_result: r.post_process_result.clone(),
                    awaiting_address_refresh: false,
                    headers: safe_headers,
                    segments: vec![],
                    protocol_label: None,
                    probe_summary: None,
                    trace_logs: vec![],
                };
                initial.insert(
                    r.task_id,
                    TaskEntry {
                        status: dto,
                        headers: r.headers,
                        method: r.method,
                        post_body_b64: r.post_body_b64,
                        proxy_override: None,
                        max_connections: r.max_connections,
                        explicit_max_connections: None,
                        speed_limit_bps: r.speed_limit_bps,
                        conflict_policy: None,
                        explicit_filename: true,
                        remux_backend: RemuxBackend::Auto,
                        media_selection: r
                            .media_selection_json
                            .as_deref()
                            .and_then(|s| serde_json::from_str::<MediaSelectionDto>(s).ok()),
                        subtitle_attachments: r
                            .subtitle_attachments_json
                            .as_deref()
                            .and_then(|s| {
                                serde_json::from_str::<SubtitleAttachmentsConfigDto>(s).ok()
                            }),
                        open_publish_draft_on_complete: r.open_publish_draft_on_complete,
                        server_last_modified: r.server_last_modified,
                        server_etag: r.server_etag,
                        next_retry_at: None,
                        created_at: r.created_at,
                        launch_id: 0,
                        quota_exempt: Arc::new(AtomicBool::new(r.ignore_quota)),
                        live_bytes: Arc::new(AtomicU64::new(r.downloaded_bytes)),
                        control: None,
                        media_cancel: None,
                        abort_handles: vec![],
                    },
                );
            }
        }

        let mut initial_grabbers = HashMap::new();
        if let Ok(projs) = store.list_grabber_projects() {
            for mut p in projs {
                if p.state == "crawling" {
                    p.state = "stopped".into();
                }
                initial_grabbers.insert(
                    p.config.project_id.clone(),
                    grabber::GrabberEntry {
                        status: p,
                        cancel: None,
                        run_id: 0,
                    },
                );
            }
        }

        let initial_quota = quota::QuotaState::new(settings.download_quota.clone());
        let initial_data_dir = adm_platform::data_dir();
        let initial_tool_runner: Arc<dyn ExternalToolRunner> = Arc::new(RealExternalToolRunner);
        let plugins = plugins::init_registry(initial_data_dir.clone(), store.clone(), initial_tool_runner.clone());
        Ok(Self {
            engine: Arc::new(RwLock::new(engine)),
            media: Arc::new(RwLock::new(media)),
            global_limiter,
            settings: Arc::new(RwLock::new(settings)),
            platform,
            tool_runner: Arc::new(std::sync::RwLock::new(initial_tool_runner)),
            data_dir: Arc::new(std::sync::RwLock::new(initial_data_dir)),
            platform_target_override: Arc::new(std::sync::Mutex::new(None)),
            publish_state: Arc::new(publish::PublishRuntimeState::default()),
            plugins,
            store,
            auth_token,
            ws_port,
            queues: Arc::new(RwLock::new(initial_queues)),
            tasks: Arc::new(RwLock::new(initial)),
            pending_offers: Arc::new(RwLock::new(HashMap::new())),
            pending_duplicates: Arc::new(RwLock::new(HashMap::new())),
            grabber_projects: Arc::new(RwLock::new(initial_grabbers)),
            grabber_host_cookies: Arc::new(RwLock::new(HashMap::new())),
            pending_mirrors: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            active_refresh: Arc::new(RwLock::new(None)),
            clock: Arc::new(std::sync::RwLock::new(Arc::new(scheduler::SystemClock))),
            schedule_last_fired: Arc::new(std::sync::Mutex::new(HashMap::new())),
            sync_last_run: Arc::new(std::sync::Mutex::new(HashMap::new())),
            last_scheduled_wake: Arc::new(std::sync::Mutex::new(None)),
            pending_power_actions: Arc::new(std::sync::Mutex::new(HashMap::new())),
            power_countdown_secs: Arc::new(AtomicU64::new(30)),
            live_overrides: Arc::new(std::sync::Mutex::new(
                media_worker::LiveRecordingOverrides::default(),
            )),
            quota: initial_quota,
            prefetch_overrides: Arc::new(std::sync::Mutex::new(
                prefetch::PrefetchOverrides::default(),
            )),
            shutdown_notify: Arc::new(tokio::sync::Notify::new()),
            gui_clients: Arc::new(AtomicUsize::new(0)),
            ws_listening: Arc::new(AtomicBool::new(false)),
            events_tx,
            seq_gen: Arc::new(AtomicU64::new(1000)),
        })
    }

    pub fn set_ws_listening(&self, active: bool) {
        self.ws_listening.store(active, Ordering::SeqCst);
    }

    pub fn is_ws_listening(&self) -> bool {
        self.ws_listening.load(Ordering::SeqCst)
    }

    pub fn register_gui_client(&self) {
        self.gui_clients.fetch_add(1, Ordering::SeqCst);
    }

    pub fn unregister_gui_client(&self) {
        self.gui_clients.fetch_sub(1, Ordering::SeqCst);
    }

    pub fn gui_client_count(&self) -> usize {
        self.gui_clients.load(Ordering::SeqCst)
    }

    pub fn platform(&self) -> &Arc<dyn OsPlatform> {
        &self.platform
    }

    pub fn shutdown_notified(&self) -> Arc<tokio::sync::Notify> {
        self.shutdown_notify.clone()
    }

    pub fn request_shutdown(&self) {
        self.shutdown_notify.notify_one();
    }

    pub async fn resolved_proxy_label(&self) -> String {
        self.resolved_proxy().await.display_label()
    }

    pub async fn settings(&self) -> AppSettings {
        self.settings.read().await.clone()
    }

    pub async fn apply_settings(&self, mut next: AppSettings) -> adm_core::Result<ResolvedProxy> {
        // Preserve stored secrets if a client sent back redacted placeholders (ADR-0005).
        {
            let prev = self.settings.read().await;
            settings_history::merge_download_history(&prev, &mut next);
            if next.proxy_password == REDACTED_SECRET {
                next.proxy_password = prev.proxy_password.clone();
            }
            for (next_spec, prev_spec) in [
                (&mut next.per_protocol_proxies.http, &prev.per_protocol_proxies.http),
                (&mut next.per_protocol_proxies.https, &prev.per_protocol_proxies.https),
                (&mut next.per_protocol_proxies.ftp, &prev.per_protocol_proxies.ftp),
                (&mut next.per_protocol_proxies.socks5, &prev.per_protocol_proxies.socks5),
            ] {
                if let (Some(n), Some(p)) = (next_spec.as_mut(), prev_spec.as_ref()) {
                    if n.password == REDACTED_SECRET {
                        n.password = p.password.clone();
                    }
                }
            }
            for login in &mut next.site_logins {
                if login.password == REDACTED_SECRET {
                    if let Some(old) = prev.site_logins.iter().find(|o| {
                        o.pattern.eq_ignore_ascii_case(&login.pattern)
                            && o.path_prefix == login.path_prefix
                            && o.protocol.eq_ignore_ascii_case(&login.protocol)
                            && o.username == login.username
                    }) {
                        login.password = old.password.clone();
                    }
                }
            }
        }
        if !next.download_dir.trim().is_empty() {
            let _ = std::fs::create_dir_all(&next.download_dir);
        }
        if !next.temp_download_dir.trim().is_empty() {
            let _ = std::fs::create_dir_all(&next.temp_download_dir);
        }
        let mut proxy = proxy_config_from_settings(&next);
        if let ProxyConfig::Pac {
            ref source,
            ref mut script,
        } = proxy
        {
            if script.is_none() {
                *script = adm_core::load_pac_script_async(source).await;
            }
        }
        let new_engine = Arc::new(DownloadEngine::with_proxy_bypass_and_ua(
            &proxy,
            &next.proxy_bypass_list,
            &next.default_user_agent,
        )?);
        let resolved = new_engine.resolved_proxy().clone();
        let new_media = Arc::new(MediaDownloader::with_global_limiter(
            new_engine.client().clone(),
            self.global_limiter.clone(),
        ));

        *self.engine.write().await = new_engine;
        *self.media.write().await = new_media;
        *self.settings.write().await = next.clone();
        if let Err(e) = self.store.save_settings(&next) {
            warn!(error = %e, "failed to save settings to SQLite");
        }
        let limit =
            (next.global_speed_limit_kbps > 0).then_some(next.global_speed_limit_kbps * 1024);
        self.global_limiter.set_rate(limit).await;
        self.global_limiter.set_enabled(next.speed_limiter_enabled);
        self.flush_quota_pending();
        self.quota.update_config(next.download_quota);
        self.tick_quota_window().await;
        Ok(resolved)
    }

    pub async fn current_engine(&self) -> Arc<DownloadEngine> {
        self.engine.read().await.clone()
    }

    pub async fn current_media(&self) -> Arc<MediaDownloader> {
        self.media.read().await.clone()
    }

    pub async fn resolved_proxy(&self) -> ResolvedProxy {
        self.engine.read().await.resolved_proxy().clone()
    }

    pub fn auth_token(&self) -> &str {
        &self.auth_token
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<Envelope> {
        self.events_tx.subscribe()
    }

    pub(crate) fn next_seq(&self) -> u64 {
        self.seq_gen.fetch_add(1, Ordering::Relaxed)
    }

    pub async fn list_tasks_snapshot(&self) -> Vec<TaskStatusDto> {
        let guard = self.tasks.read().await;
        let mut out: Vec<TaskStatusDto> = guard
            .values()
            .map(|e| {
                let mut dto = e.status.clone();
                dto.server_last_modified = e.server_last_modified.clone();
                dto
            })
            .collect();
        out.sort_by(|a, b| {
            a.queue_order
                .cmp(&b.queue_order)
                .then_with(|| a.filename.cmp(&b.filename))
        });
        out
    }
}

#[cfg(test)] mod property_tests;
#[cfg(test)] mod property_state_tests;
