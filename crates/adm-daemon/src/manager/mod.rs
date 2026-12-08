mod dispatch;
pub mod title;
mod workers;

use adm_core::{DownloadControl, DownloadEngine, ProxyConfig, ResolvedProxy};
use adm_ipc::{Envelope, TaskStatusDto, DEFAULT_WS_PORT};
use adm_media::{MediaDownloader, RemuxBackend};
use adm_store::{classify_category, unix_now, AppSettings, StoredTask, TaskStore};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use tracing::{info, warn};
use uuid::Uuid;

use dispatch::proxy_config_from_settings;

pub struct TaskEntry {
    pub status: TaskStatusDto,
    pub headers: HashMap<String, String>,
    pub max_connections: usize,
    pub speed_limit_bps: Option<u64>,
    pub control: Option<DownloadControl>,
    pub media_cancel: Option<Arc<AtomicBool>>,
    pub abort_handles: Vec<tokio::task::AbortHandle>,
}

#[derive(Clone)]
pub struct DownloadManager {
    engine: Arc<RwLock<Arc<DownloadEngine>>>,
    media: Arc<RwLock<Arc<MediaDownloader>>>,
    settings: Arc<RwLock<AppSettings>>,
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
        let mut settings = store.load_settings().unwrap_or_default();
        if settings.download_dir.trim().is_empty() {
            settings.download_dir = download_dir.display().to_string();
        }
        std::fs::create_dir_all(&settings.download_dir)?;

        let proxy = proxy_config_from_settings(&settings);
        let engine = Arc::new(DownloadEngine::with_proxy_and_ua(
            &proxy,
            &settings.default_user_agent,
        )?);
        let media = Arc::new(MediaDownloader::new(engine.client().clone()));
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
                    segments: vec![],
                };
                initial.insert(
                    r.task_id,
                    TaskEntry {
                        status: dto,
                        headers: r.headers,
                        max_connections: r.max_connections,
                        speed_limit_bps: r.speed_limit_bps,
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
            settings: Arc::new(RwLock::new(settings)),
            store,
            auth_token,
            ws_port,
            tasks: Arc::new(RwLock::new(initial)),
            events_tx,
            seq_gen: Arc::new(AtomicU64::new(1000)),
        })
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
        let new_media = Arc::new(MediaDownloader::new(new_engine.client().clone()));

        *self.engine.write().await = new_engine;
        *self.media.write().await = new_media;
        *self.settings.write().await = next.clone();
        if let Err(e) = self.store.save_settings(&next) {
            warn!(error = %e, "failed to save settings to SQLite");
        }
        let limit = (next.global_speed_limit_kbps > 0).then_some(next.global_speed_limit_kbps * 1024);
        self.set_global_speed_limit(limit).await;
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
        let new_media = Arc::new(MediaDownloader::new(new_engine.client().clone()));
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
    ) -> String {
        if is_media_manifest_url(&url) {
            let resolved_name = self.resolve_media_filename(&url, &filename, &headers).await;
            info!(%url, output = %resolved_name, "auto-routing manifest URL to HLS/DASH media pipeline");
            return self
                .spawn_media_download(url, resolved_name, headers, RemuxBackend::Auto)
                .await;
        }

        let dir = PathBuf::from(self.settings().await.download_dir);
        let _ = std::fs::create_dir_all(&dir);
        let task_id = Uuid::new_v4().to_string();
        let output_path = dir.join(&filename);
        let category = classify_category(&filename, "file");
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
            max_connections: max_connections.max(1),
            speed_limit_bps,
            headers: headers.clone(),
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
            segments: vec![],
        };

        let control = DownloadControl::new(speed_limit_bps);
        self.tasks.write().await.insert(
            task_id.clone(),
            TaskEntry {
                status: dto,
                headers: headers.clone(),
                max_connections: max_connections.max(1),
                speed_limit_bps,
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
            max_connections.max(1),
            speed_limit_bps,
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
        let dir = PathBuf::from(self.settings().await.download_dir);
        let _ = std::fs::create_dir_all(&dir);
        let task_id = Uuid::new_v4().to_string();
        let output_path = dir.join(&filename);
        let category = classify_category(&filename, "media");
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
            segments: vec![],
        };
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.tasks.write().await.insert(
            task_id.clone(),
            TaskEntry {
                status: dto,
                headers: headers.clone(),
                max_connections: 8,
                speed_limit_bps: None,
                control: None,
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
        );
        task_id
    }

    pub async fn pause_task(&self, task_id: &str) -> bool {
        let mut guard = self.tasks.write().await;
        let Some(entry) = guard.get_mut(task_id) else {
            return false;
        };
        let mut stopped = false;
        if let Some(ctrl) = entry.control.take() {
            ctrl.cancel();
            stopped = true;
        }
        if let Some(flag) = entry.media_cancel.take() {
            flag.store(true, Ordering::SeqCst);
            stopped = true;
        }
        for h in entry.abort_handles.drain(..) {
            h.abort();
            stopped = true;
        }
        if stopped || entry.status.status.starts_with("downloading") || entry.status.status == "remuxing" || entry.status.status == "fetching manifest" {
            entry.status.status = "paused".into();
            entry.status.speed_bps = 0;
            entry.status.active_workers = 0;
            let _ = self.store.update_progress(
                task_id,
                entry.status.downloaded_bytes,
                entry.status.total_bytes,
                entry.status.total_splits,
                "paused",
            );
            return true;
        }
        false
    }

    pub async fn stop_all_tasks(&self) {
        let ids: Vec<String> = self.tasks.read().await.keys().cloned().collect();
        for id in ids {
            self.pause_task(&id).await;
        }
    }

    pub async fn resume_task(&self, task_id: &str) -> bool {
        let mut guard = self.tasks.write().await;
        let Some(entry) = guard.get_mut(task_id) else {
            return false;
        };
        if entry.status.status == "downloading" || entry.status.status.starts_with("completed") {
            return false;
        }

        if entry.status.task_kind == "media" || is_media_manifest_url(&entry.status.url) {
            let url = entry.status.url.clone();
            let output_path = PathBuf::from(&entry.status.output_path);
            let headers = entry.headers.clone();
            let cancel_flag = Arc::new(AtomicBool::new(false));
            entry.media_cancel = Some(cancel_flag.clone());
            entry.status.task_kind = "media".into();
            entry.status.status = "fetching manifest".into();
            let _ = self.store.update_progress(
                task_id,
                entry.status.downloaded_bytes,
                entry.status.total_bytes,
                0,
                "downloading",
            );
            drop(guard);
            self.launch_media_worker(
                task_id.to_string(),
                url,
                output_path,
                headers,
                RemuxBackend::Auto,
                cancel_flag,
            );
            return true;
        }

        let control = DownloadControl::new(entry.speed_limit_bps);
        entry.control = Some(control.clone());
        entry.status.status = "downloading".into();
        let url = entry.status.url.clone();
        let filename = entry.status.filename.clone();
        let output_path = PathBuf::from(&entry.status.output_path);
        let headers = entry.headers.clone();
        let max_conns = entry.max_connections;
        let speed_limit = entry.speed_limit_bps;
        let _ = self.store.update_progress(
            task_id,
            entry.status.downloaded_bytes,
            entry.status.total_bytes,
            entry.status.total_splits,
            "downloading",
        );
        drop(guard);

        self.launch_file_worker(
            task_id.to_string(),
            url,
            filename,
            output_path,
            headers,
            max_conns,
            speed_limit,
            control,
        );
        true
    }

    pub async fn delete_task(&self, task_id: &str, delete_file: bool) -> bool {
        let removed = self.tasks.write().await.remove(task_id);
        let Some(entry) = removed else {
            return false;
        };
        if let Some(ctrl) = entry.control {
            ctrl.cancel();
        }
        if let Some(flag) = entry.media_cancel {
            flag.store(true, Ordering::SeqCst);
        }
        for h in entry.abort_handles {
            h.abort();
        }
        let _ = self.store.delete_task(task_id);
        let p = PathBuf::from(&entry.status.output_path);
        let _ = std::fs::remove_file(adm_core::checkpoint_path_for(&p));
        if delete_file {
            let _ = std::fs::remove_file(&p);
        }
        true
    }

    pub async fn delete_all_tasks(&self) {
        let ids: Vec<String> = self.tasks.read().await.keys().cloned().collect();
        for id in ids {
            self.delete_task(&id, false).await;
        }
    }

    pub async fn set_global_speed_limit(&self, rate_bps: Option<u64>) {
        let controls: Vec<DownloadControl> = {
            let mut guard = self.tasks.write().await;
            let mut list = Vec::new();
            for entry in guard.values_mut() {
                entry.speed_limit_bps = rate_bps;
                if let Some(c) = &entry.control {
                    list.push(c.clone());
                }
            }
            list
        };
        for c in controls {
            c.set_speed_limit(rate_bps).await;
        }
    }
}

pub fn is_media_manifest_url(url: &str) -> bool {
    let clean = url.split('?').next().unwrap_or(url).split('#').next().unwrap_or(url);
    let lower = clean.to_ascii_lowercase();
    lower.ends_with(".m3u8") || lower.ends_with(".mpd")
}

pub(crate) fn ensure_mp4_extension(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".m3u8") {
        format!("{}.mp4", &name[..name.len() - 5])
    } else if lower.ends_with(".mpd") {
        format!("{}.mp4", &name[..name.len() - 4])
    } else if lower.ends_with(".mp4") || lower.ends_with(".mkv") {
        name.to_string()
    } else {
        format!("{name}.mp4")
    }
}

pub(crate) fn media_mp4_name(url: &str) -> String {
    let base = infer_name_from_url(url);
    ensure_mp4_extension(&base)
}

pub(crate) fn infer_name_from_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.path_segments().and_then(|mut s| s.next_back()).map(str::to_string))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("download_{DEFAULT_WS_PORT}.bin"))
}
