use adm_core::DownloadControl;
use adm_ipc::{
    TaskCompletionAction, TaskStatusDto, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, MAIN_QUEUE_ID,
};
use adm_media::RemuxBackend;
use adm_store::{unix_now, StoredTask};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use uuid::Uuid;

use super::queue::active_count_in_queue;
use super::title::{self, media_mp4_name};
use super::{DownloadManager, TaskEntry};

impl DownloadManager {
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
                expected_checksum: None,
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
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
                expected_checksum: None,
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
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
