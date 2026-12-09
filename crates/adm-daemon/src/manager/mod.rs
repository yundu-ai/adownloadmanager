mod categories;
mod dispatch;
mod lifecycle;
pub mod title;
mod workers;

use adm_core::{DownloadControl, DownloadEngine, ProxyConfig, ResolvedProxy, TokenBucketLimiter};
use adm_ipc::{ConflictPolicy, Envelope, TaskStatusDto};
use adm_media::{MediaDownloader, RemuxBackend};
use adm_platform::{OsPlatform, RealOsPlatform};
use adm_store::{unix_now, AppSettings, StoredTask, TaskStore};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use tracing::{info, warn};
use uuid::Uuid;

use dispatch::proxy_config_from_settings;
pub use title::is_media_manifest_url;
pub(crate) use title::{infer_name_from_url, media_mp4_name};

pub struct TaskEntry {
    pub status: TaskStatusDto,
    pub headers: HashMap<String, String>,
    pub method: String,
    pub post_body_b64: Option<String>,
    pub max_connections: usize,
    pub speed_limit_bps: Option<u64>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub control: Option<DownloadControl>,
    pub media_cancel: Option<Arc<AtomicBool>>,
    pub abort_handles: Vec<tokio::task::AbortHandle>,
}

#[derive(Clone)]
pub struct DownloadManager {
    engine: Arc<RwLock<Arc<DownloadEngine>>>,
    media: Arc<RwLock<Arc<MediaDownloader>>>,
    global_limiter: TokenBucketLimiter,
    settings: Arc<RwLock<AppSettings>>,
    platform: Arc<dyn OsPlatform>,
    pub(crate) store: TaskStore,
    pub(crate) auth_token: String,
    pub(crate) ws_port: u16,
    pub(crate) tasks: Arc<RwLock<HashMap<String, TaskEntry>>>,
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
        Self::with_platform(
            download_dir,
            auth_token,
            ws_port,
            store,
            Arc::new(RealOsPlatform),
        )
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
        std::fs::create_dir_all(&settings.download_dir)?;

        let proxy = proxy_config_from_settings(&settings);
        let engine = Arc::new(DownloadEngine::with_proxy_and_ua(
            &proxy,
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
        let mut initial = HashMap::new();
        if let Ok(rows) = store.list_tasks() {
            for r in rows {
                let dto = TaskStatusDto {
                    task_id: r.task_id.clone(),
                    url: r.url.clone(),
                    filename: r.filename.clone(),
                    output_path: r.output_path.clone(),
                    category: r.category.clone(),
                    task_kind: r.task_kind.clone(),
                    downloaded_bytes: r.downloaded_bytes,
                    total_bytes: r.total_bytes,
                    speed_bps: 0,
                    active_workers: 0,
                    total_splits: r.total_splits,
                    status: r.status.clone(),
                    speed_limit_bps: r.speed_limit_bps,
                    segments: vec![],
                };
                initial.insert(
                    r.task_id,
                    TaskEntry {
                        status: dto,
                        headers: r.headers,
                        method: r.method,
                        post_body_b64: r.post_body_b64,
                        max_connections: r.max_connections,
                        speed_limit_bps: r.speed_limit_bps,
                        conflict_policy: None,
                        control: None,
                        media_cancel: None,
                        abort_handles: vec![],
                    },
                );
            }
        }

        Ok(Self {
            engine: Arc::new(RwLock::new(engine)),
            media: Arc::new(RwLock::new(media)),
            global_limiter,
            settings: Arc::new(RwLock::new(settings)),
            platform,
            store,
            auth_token,
            ws_port,
            tasks: Arc::new(RwLock::new(initial)),
            events_tx,
            seq_gen: Arc::new(AtomicU64::new(1000)),
        })
    }

    pub fn platform(&self) -> &Arc<dyn OsPlatform> {
        &self.platform
    }

    pub async fn resolved_proxy_label(&self) -> String {
        let r = self.resolved_proxy().await;
        match r.url {
            Some(u) => format!("{u} ({})", r.source),
            None => r.source.to_string(),
        }
    }

    pub async fn settings(&self) -> AppSettings {
        self.settings.read().await.clone()
    }

    pub async fn apply_settings(&self, next: AppSettings) -> adm_core::Result<ResolvedProxy> {
        if !next.download_dir.trim().is_empty() {
            let _ = std::fs::create_dir_all(&next.download_dir);
        }
        let proxy = proxy_config_from_settings(&next);
        let new_engine = Arc::new(DownloadEngine::with_proxy_and_ua(
            &proxy,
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

    pub async fn set_proxy(&self, config: ProxyConfig) -> adm_core::Result<ResolvedProxy> {
        let mut s = self.settings().await;
        match &config {
            ProxyConfig::System => s.proxy_mode = "system".into(),
            ProxyConfig::Direct => s.proxy_mode = "direct".into(),
            ProxyConfig::Custom(_) => s.proxy_mode = "manual".into(),
        }
        let new_engine = Arc::new(DownloadEngine::with_proxy_and_ua(&config, &s.default_user_agent)?);
        let resolved = new_engine.resolved_proxy().clone();
        let new_media = Arc::new(MediaDownloader::with_global_limiter(
            new_engine.client().clone(),
            self.global_limiter.clone(),
        ));
        *self.engine.write().await = new_engine;
        *self.media.write().await = new_media;
        *self.settings.write().await = s.clone();
        let _ = self.store.save_settings(&s);
        Ok(resolved)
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
        let mut out: Vec<TaskStatusDto> = guard.values().map(|e| e.status.clone()).collect();
        out.sort_by(|a, b| a.filename.cmp(&b.filename));
        out
    }

    pub async fn spawn_file_download(
        &self,
        url: String,
        filename: String,
        headers: HashMap<String, String>,
        max_connections: usize,
        speed_limit_bps: Option<u64>,
        conflict_policy: Option<ConflictPolicy>,
    ) -> String {
        self.spawn_file_download_with_options(
            url,
            filename,
            headers,
            Some(max_connections),
            speed_limit_bps,
            conflict_policy,
            None,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn spawn_file_download_with_options(
        &self,
        url: String,
        filename: String,
        headers: HashMap<String, String>,
        explicit_max_connections: Option<usize>,
        speed_limit_bps: Option<u64>,
        conflict_policy: Option<ConflictPolicy>,
        method: Option<String>,
        post_body_b64: Option<String>,
    ) -> String {
        let normalized_method = method
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| "GET".to_string());

        if normalized_method == "GET" && is_media_manifest_url(&url) {
            let resolved_name = self.resolve_media_filename(&url, &filename, &headers).await;
            info!(%url, output = %resolved_name, "auto-routing manifest URL to HLS/DASH media pipeline");
            return self
                .spawn_media_download(url, resolved_name, headers, RemuxBackend::Auto)
                .await;
        }

        let speed_limit_bps = speed_limit_bps.filter(|&r| r > 0);
        let effective_conns = self
            .resolve_effective_connections(&url, explicit_max_connections)
            .await;
        let (category, dir) = self.resolve_category_and_dir(&filename, "file").await;
        let effective_policy = conflict_policy.unwrap_or(self.settings().await.conflict_policy);
        let task_id = Uuid::new_v4().to_string();
        let output_path = dir.join(&filename);
        let now = unix_now();

        let stored = StoredTask {
            task_id: task_id.clone(),
            url: url.clone(),
            filename: filename.clone(),
            output_path: output_path.display().to_string(),
            category: category.clone(),
            task_kind: "file".into(),
            status: "downloading".into(),
            downloaded_bytes: 0,
            total_bytes: None,
            total_splits: 0,
            max_connections: effective_conns,
            speed_limit_bps,
            headers: headers.clone(),
            method: normalized_method.clone(),
            post_body_b64: post_body_b64.clone(),
            created_at: now,
            updated_at: now,
        };
        if let Err(e) = self.store.upsert_task(&stored) {
            warn!(error = %e, "failed to persist new task");
        }

        let dto = TaskStatusDto {
            task_id: task_id.clone(),
            url: url.clone(),
            filename: filename.clone(),
            output_path: output_path.display().to_string(),
            category,
            task_kind: "file".into(),
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: 0,
            active_workers: 0,
            total_splits: 0,
            status: "downloading".into(),
            speed_limit_bps,
            segments: vec![],
        };

        let control = DownloadControl::with_global_limiter(
            Some(self.global_limiter.clone()),
            speed_limit_bps,
        );
        self.tasks.write().await.insert(
            task_id.clone(),
            TaskEntry {
                status: dto,
                headers: headers.clone(),
                method: normalized_method.clone(),
                post_body_b64: post_body_b64.clone(),
                max_connections: effective_conns,
                speed_limit_bps,
                conflict_policy,
                control: Some(control.clone()),
                media_cancel: None,
                abort_handles: vec![],
            },
        );

        self.launch_file_worker(
            task_id.clone(),
            url,
            filename,
            output_path,
            headers,
            normalized_method,
            post_body_b64,
            effective_conns,
            speed_limit_bps,
            effective_policy,
            control,
        );
        task_id
    }

    pub async fn resolve_media_filename(
        &self,
        manifest_url: &str,
        preferred_name: &str,
        headers: &HashMap<String, String>,
    ) -> String {
        let trimmed = preferred_name.trim();
        let is_generic = trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("video.mp4")
            || trimmed.eq_ignore_ascii_case("index.m3u8")
            || trimmed.eq_ignore_ascii_case("master.m3u8")
            || trimmed.eq_ignore_ascii_case("playlist.m3u8")
            || trimmed.to_ascii_lowercase().ends_with(".m3u8")
            || trimmed.to_ascii_lowercase().ends_with(".mpd");

        if !is_generic {
            if let Some(clean) = title::title_to_mp4_filename(trimmed) {
                return clean;
            }
        }

        // If a Referer webpage URL was supplied, fetch its HTML <title> (just like IDM!)
        if let Some(referer) = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
            .map(|(_, v)| v.as_str())
        {
            let client = self.current_engine().await.client().clone();
            if let Some(page_title) = title::fetch_page_title(&client, referer, headers).await {
                if let Some(clean) = title::title_to_mp4_filename(&page_title) {
                    return clean;
                }
            }
        }

        if !trimmed.is_empty() {
            if let Some(clean) = title::title_to_mp4_filename(trimmed) {
                return clean;
            }
        }
        media_mp4_name(manifest_url)
    }

    pub async fn spawn_media_download(
        &self,
        manifest_url: String,
        filename: String,
        headers: HashMap<String, String>,
        backend: RemuxBackend,
    ) -> String {
        let filename = self
            .resolve_media_filename(&manifest_url, &filename, &headers)
            .await;
        let (category, dir) = self.resolve_category_and_dir(&filename, "media").await;
        let task_id = Uuid::new_v4().to_string();
        let output_path = dir.join(&filename);
        let now = unix_now();

        let stored = StoredTask {
            task_id: task_id.clone(),
            url: manifest_url.clone(),
            filename: filename.clone(),
            output_path: output_path.display().to_string(),
            category: category.clone(),
            task_kind: "media".into(),
            status: "downloading".into(),
            downloaded_bytes: 0,
            total_bytes: None,
            total_splits: 0,
            max_connections: 8,
            speed_limit_bps: None,
            headers: headers.clone(),
            method: "GET".into(),
            post_body_b64: None,
            created_at: now,
            updated_at: now,
        };
        let _ = self.store.upsert_task(&stored);

        let dto = TaskStatusDto {
            task_id: task_id.clone(),
            url: manifest_url.clone(),
            filename,
            output_path: output_path.display().to_string(),
            category,
            task_kind: "media".into(),
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: 0,
            active_workers: 8,
            total_splits: 0,
            status: "fetching manifest".into(),
            speed_limit_bps: None,
            segments: vec![],
        };
        let control = DownloadControl::with_global_limiter(Some(self.global_limiter.clone()), None);
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.tasks.write().await.insert(
            task_id.clone(),
            TaskEntry {
                status: dto,
                headers: headers.clone(),
                method: "GET".into(),
                post_body_b64: None,
                max_connections: 8,
                speed_limit_bps: None,
                conflict_policy: None,
                control: Some(control.clone()),
                media_cancel: Some(cancel_flag.clone()),
                abort_handles: vec![],
            },
        );

        self.launch_media_worker(
            task_id.clone(),
            manifest_url,
            output_path,
            headers,
            backend,
            cancel_flag,
            control,
        );
        task_id
    }
}
