use adm_core::DownloadControl;
use adm_ipc::{
    ConflictPolicy, TaskCompletionAction, TaskStatusDto, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT,
    MAIN_QUEUE_ID,
};
use adm_media::RemuxBackend;
use adm_store::{resolve_category_dir, unix_now, StoredTask};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tracing::{info, warn};
use uuid::Uuid;

use super::queue::active_count_in_queue;
use super::title::{self, is_media_manifest_url, media_mp4_name};
use super::{DownloadManager, TaskEntry};

pub struct FileDownloadParams {
    pub url: String,
    pub filename: String,
    pub headers: HashMap<String, String>,
    pub explicit_max_connections: Option<usize>,
    pub speed_limit_bps: Option<u64>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub method: Option<String>,
    pub post_body_b64: Option<String>,
    pub category_override: Option<String>,
    pub save_dir_override: Option<PathBuf>,
    pub queue_id: Option<String>,
    pub start_paused: bool,
    pub known_total_bytes: Option<u64>,
}

impl DownloadManager {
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
        self.spawn_file_download_params(FileDownloadParams {
            url,
            filename,
            headers,
            explicit_max_connections,
            speed_limit_bps,
            conflict_policy,
            method,
            post_body_b64,
            category_override: None,
            save_dir_override: None,
            queue_id: None,
            start_paused: false,
            known_total_bytes: None,
        })
        .await
    }

    pub async fn spawn_file_download_params(&self, params: FileDownloadParams) -> String {
        let FileDownloadParams {
            url,
            filename,
            headers,
            explicit_max_connections,
            speed_limit_bps,
            conflict_policy,
            method,
            post_body_b64,
            category_override,
            save_dir_override,
            queue_id,
            start_paused,
            known_total_bytes,
        } = params;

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
                .spawn_media_download_with_limit(
                    url,
                    resolved_name,
                    headers,
                    RemuxBackend::Auto,
                    speed_limit_bps.filter(|&r| r > 0),
                )
                .await;
        }

        let speed_limit_bps = speed_limit_bps.filter(|&r| r > 0);
        let effective_conns = self
            .resolve_effective_connections(&url, explicit_max_connections)
            .await;
        let (category, dir) = match (category_override, save_dir_override) {
            (Some(cat), Some(dir)) => {
                let _ = std::fs::create_dir_all(&dir);
                (cat, dir)
            }
            (None, Some(dir)) => {
                let (cat, _) = self.resolve_category_and_dir(&filename, "file").await;
                let _ = std::fs::create_dir_all(&dir);
                (cat, dir)
            }
            (Some(cat), None) => {
                let base_dir = PathBuf::from(self.settings().await.download_dir);
                let categories = self.list_categories();
                let rule = categories
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(&cat) || c.id.eq_ignore_ascii_case(&cat));
                let dir = resolve_category_dir(&base_dir, rule, &cat);
                let _ = std::fs::create_dir_all(&dir);
                (rule.map(|r| r.name.clone()).unwrap_or(cat), dir)
            }
            (None, None) => self.resolve_category_and_dir(&filename, "file").await,
        };
        let effective_policy = conflict_policy.unwrap_or(self.settings().await.conflict_policy);
        let task_id = Uuid::new_v4().to_string();
        let output_path = dir.join(&filename);
        let requested_queue = queue_id
            .filter(|q| !q.trim().is_empty())
            .unwrap_or_else(|| MAIN_QUEUE_ID.to_string());
        let now = unix_now();

        let (launch_control, dto, final_filename, final_output_path) = {
            let queues_guard = self.queues.read().await;
            let queue_id = if queues_guard.contains_key(&requested_queue) {
                requested_queue
            } else {
                MAIN_QUEUE_ID.to_string()
            };
            let mut tasks_guard = self.tasks.write().await;

            // Prevent concurrent same-name tasks from writing into the same `.admpart` file
            // when AutoRename is active by pre-reserving a unique target path.
            let mut target_path = output_path;
            if effective_policy == ConflictPolicy::AutoRename {
                let mut candidate = target_path.clone();
                let mut suffix = 1u32;
                while tasks_guard.values().any(|e| {
                    (super::queue::is_active_status(&e.status.status)
                        || e.status.status == "queued")
                        && e.status.output_path == candidate.display().to_string()
                }) {
                    candidate = adm_core::numbered_candidate(&target_path, suffix);
                    suffix += 1;
                }
                target_path = candidate;
            }
            let target_filename = target_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&filename)
                .to_string();

            let queue_order = self.store.next_queue_order(&queue_id).unwrap_or(1);
            let (q_running, q_limit) = queues_guard
                .get(&queue_id)
                .map(|q| (q.running, q.max_concurrent.max(1)))
                .unwrap_or((true, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT));
            let active = active_count_in_queue(&tasks_guard, &queue_id);
            let start_now = !start_paused && q_running && active < q_limit;
            let initial_status = if start_paused {
                "paused"
            } else if start_now {
                "downloading"
            } else {
                "queued"
            };
            let launch_id = if start_now { self.next_seq() } else { 0 };
            let control = start_now.then(|| {
                DownloadControl::with_global_limiter(
                    Some(self.global_limiter.clone()),
                    speed_limit_bps,
                )
            });

            let referer_val = headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                .map(|(_, v)| v.clone());
            let stored = StoredTask {
                task_id: task_id.clone(),
                url: url.clone(),
                filename: target_filename.clone(),
                output_path: target_path.display().to_string(),
                category: category.clone(),
                queue_id: queue_id.clone(),
                queue_order,
                task_kind: "file".into(),
                status: initial_status.into(),
                downloaded_bytes: 0,
                total_bytes: known_total_bytes,
                total_splits: 0,
                max_connections: effective_conns,
                speed_limit_bps,
                headers: headers.clone(),
                method: normalized_method.clone(),
                post_body_b64: post_body_b64.clone(),
                referer: referer_val.clone(),
                description: None,
                created_at: now,
                updated_at: now,
            };
            if let Err(e) = self.store.upsert_task(&stored) {
                warn!(error = %e, "failed to persist new task");
            }

            let dto = TaskStatusDto {
                task_id: task_id.clone(),
                url: url.clone(),
                filename: target_filename.clone(),
                output_path: target_path.display().to_string(),
                category,
                queue_id,
                queue_order,
                task_kind: "file".into(),
                downloaded_bytes: 0,
                total_bytes: known_total_bytes,
                speed_bps: 0,
                active_workers: 0,
                total_splits: 0,
                status: initial_status.into(),
                speed_limit_bps,
                completion_action: TaskCompletionAction::None,
                created_at: now,
                referer: referer_val,
                description: None,
                segments: vec![],
            };
            tasks_guard.insert(
                task_id.clone(),
                TaskEntry {
                    status: dto.clone(),
                    headers: headers.clone(),
                    method: normalized_method.clone(),
                    post_body_b64: post_body_b64.clone(),
                    max_connections: effective_conns,
                    explicit_max_connections,
                    speed_limit_bps,
                    conflict_policy,
                    remux_backend: RemuxBackend::Auto,
                    created_at: now,
                    launch_id,
                    control: control.clone(),
                    media_cancel: None,
                    abort_handles: vec![],
                },
            );
            (
                control.map(|c| (c, launch_id)),
                dto,
                target_filename,
                target_path,
            )
        };

        if let Some((control, launch_id)) = launch_control {
            self.launch_file_worker(
                task_id.clone(),
                url,
                final_filename,
                final_output_path,
                headers,
                normalized_method,
                post_body_b64,
                effective_conns,
                speed_limit_bps,
                effective_policy,
                control,
                launch_id,
            );
        } else {
            self.broadcast_task_progress(&dto);
        }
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
        self.spawn_media_download_with_limit(manifest_url, filename, headers, backend, None)
            .await
    }

    pub async fn spawn_media_download_with_limit(
        &self,
        manifest_url: String,
        filename: String,
        headers: HashMap<String, String>,
        backend: RemuxBackend,
        speed_limit_bps: Option<u64>,
    ) -> String {
        let speed_limit_bps = speed_limit_bps.filter(|&r| r > 0);
        let filename = self
            .resolve_media_filename(&manifest_url, &filename, &headers)
            .await;
        let (category, dir) = self.resolve_category_and_dir(&filename, "media").await;
        let task_id = Uuid::new_v4().to_string();
        let output_path = dir.join(&filename);
        let queue_id = MAIN_QUEUE_ID.to_string();
        let now = unix_now();

        let (launch_media, dto) = {
            let queues_guard = self.queues.read().await;
            let mut tasks_guard = self.tasks.write().await;
            let queue_order = self.store.next_queue_order(&queue_id).unwrap_or(1);
            let (q_running, q_limit) = queues_guard
                .get(&queue_id)
                .map(|q| (q.running, q.max_concurrent.max(1)))
                .unwrap_or((true, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT));
            let active = active_count_in_queue(&tasks_guard, &queue_id);
            let start_now = q_running && active < q_limit;
            let stored_status = if start_now { "downloading" } else { "queued" };
            let dto_status = if start_now {
                "fetching manifest"
            } else {
                "queued"
            };
            let launch_id = if start_now { self.next_seq() } else { 0 };
            let cancel_flag = start_now.then(|| Arc::new(AtomicBool::new(false)));
            let control = start_now.then(|| {
                DownloadControl::with_global_limiter(
                    Some(self.global_limiter.clone()),
                    speed_limit_bps,
                )
            });

            let referer_val = headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                .map(|(_, v)| v.clone());
            let stored = StoredTask {
                task_id: task_id.clone(),
                url: manifest_url.clone(),
                filename: filename.clone(),
                output_path: output_path.display().to_string(),
                category: category.clone(),
                queue_id: queue_id.clone(),
                queue_order,
                task_kind: "media".into(),
                status: stored_status.into(),
                downloaded_bytes: 0,
                total_bytes: None,
                total_splits: 0,
                max_connections: 8,
                speed_limit_bps,
                headers: headers.clone(),
                method: "GET".into(),
                post_body_b64: None,
                referer: referer_val.clone(),
                description: None,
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
                queue_id,
                queue_order,
                task_kind: "media".into(),
                downloaded_bytes: 0,
                total_bytes: None,
                speed_bps: 0,
                active_workers: if start_now { 8 } else { 0 },
                total_splits: 0,
                status: dto_status.into(),
                speed_limit_bps,
                completion_action: TaskCompletionAction::None,
                created_at: now,
                referer: referer_val,
                description: None,
                segments: vec![],
            };
            tasks_guard.insert(
                task_id.clone(),
                TaskEntry {
                    status: dto.clone(),
                    headers: headers.clone(),
                    method: "GET".into(),
                    post_body_b64: None,
                    max_connections: 8,
                    explicit_max_connections: None,
                    speed_limit_bps,
                    conflict_policy: None,
                    remux_backend: backend,
                    created_at: now,
                    launch_id,
                    control: control.clone(),
                    media_cancel: cancel_flag.clone(),
                    abort_handles: vec![],
                },
            );
            let launch = cancel_flag.zip(control).map(|(f, c)| (f, c, launch_id));
            (launch, dto)
        };

        if let Some((cancel_flag, control, launch_id)) = launch_media {
            self.launch_media_worker(
                task_id.clone(),
                manifest_url,
                output_path,
                headers,
                backend,
                cancel_flag,
                control,
                launch_id,
            );
        } else {
            self.broadcast_task_progress(&dto);
        }
        task_id
    }
}
