use adm_core::DownloadControl;
use adm_ipc::{
    MediaProbeResultDto, MediaSelectionDto, MediaVariantDto, TaskCompletionAction, TaskStatusDto,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, MAIN_QUEUE_ID,
};
use adm_media::RemuxBackend;
use adm_store::{resolve_category_dir, unix_now, StoredTask};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use uuid::Uuid;

use super::queue::active_count_in_queue;
use super::title::{self, media_mp4_name};
use super::{DownloadManager, TaskEntry};

pub struct MediaDownloadParams {
    pub manifest_url: String,
    pub filename: String,
    pub headers: HashMap<String, String>,
    pub backend: RemuxBackend,
    pub speed_limit_bps: Option<u64>,
    pub category_override: Option<String>,
    pub save_dir_override: Option<PathBuf>,
    pub queue_id: Option<String>,
    pub start_paused: bool,
    pub expected_checksum: Option<String>,
    pub selection: Option<MediaSelectionDto>,
    pub proxy_override: Option<String>,
}

impl DownloadManager {
    pub async fn probe_media_manifest(
        &self,
        manifest_url: &str,
        headers: &HashMap<String, String>,
        page_title: Option<&str>,
    ) -> Result<MediaProbeResultDto, String> {
        let media = self.current_media().await;
        let report = media
            .probe_manifest(manifest_url, headers)
            .await
            .map_err(|e| e.to_string())?;
        let suggested_title = self
            .resolve_media_filename(manifest_url, page_title.unwrap_or(""), headers)
            .await;

        let map_var = |v: adm_media::MediaVariantInfo| MediaVariantDto {
            id: v.id,
            kind: v.kind,
            label: v.label,
            width: v.width,
            height: v.height,
            frame_rate: v.frame_rate,
            bandwidth_bps: v.bandwidth_bps,
            codecs: v.codecs,
            language: v.language,
            estimated_bytes: v.estimated_bytes,
            is_default: v.is_default,
        };

        Ok(MediaProbeResultDto {
            protocol: report.protocol,
            manifest_url: report.manifest_url,
            suggested_title,
            duration_secs: report.duration_secs,
            is_live: report.is_live,
            video_variants: report.video_variants.into_iter().map(map_var).collect(),
            audio_tracks: report.audio_tracks.into_iter().map(map_var).collect(),
            subtitle_tracks: report.subtitle_tracks.into_iter().map(map_var).collect(),
            is_drm_protected: report.is_drm_protected,
            drm_systems: report.drm_systems,
            drm_message: report.drm_message,
        })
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
        self.spawn_media_download_params(MediaDownloadParams {
            manifest_url,
            filename,
            headers,
            backend,
            speed_limit_bps,
            category_override: None,
            save_dir_override: None,
            queue_id: None,
            start_paused: false,
            expected_checksum: None,
            selection: None,
            proxy_override: None,
        })
        .await
    }

    pub async fn spawn_media_download_params(&self, params: MediaDownloadParams) -> String {
        let MediaDownloadParams {
            manifest_url,
            filename,
            headers,
            backend,
            speed_limit_bps,
            category_override,
            save_dir_override,
            queue_id,
            start_paused,
            expected_checksum,
            selection,
            proxy_override,
        } = params;

        let speed_limit_bps = speed_limit_bps.filter(|&r| r > 0);
        let filename = super::offers::sanitize_task_filename(
            &self
                .resolve_media_filename(&manifest_url, &filename, &headers)
                .await,
        );
        let (category, dir) = match (category_override, save_dir_override) {
            (Some(cat), Some(dir)) => {
                let _ = std::fs::create_dir_all(&dir);
                (cat, dir)
            }
            (None, Some(dir)) => {
                let (cat, _) = self
                    .resolve_category_and_dir(&manifest_url, &filename, "media")
                    .await;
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
            (None, None) => {
                self.resolve_category_and_dir(&manifest_url, &filename, "media")
                    .await
            }
        };
        let task_id = Uuid::new_v4().to_string();
        let output_path = dir.join(&filename);
        let requested_queue = queue_id
            .filter(|q| !q.trim().is_empty())
            .unwrap_or_else(|| MAIN_QUEUE_ID.to_string());
        let now = unix_now();

        let (launch_media, dto) = {
            let queues_guard = self.queues.read().await;
            let queue_id = if queues_guard.contains_key(&requested_queue) {
                requested_queue
            } else {
                MAIN_QUEUE_ID.to_string()
            };
            let mut tasks_guard = self.tasks.write().await;
            let queue_order = self.store.next_queue_order(&queue_id).unwrap_or(1);
            let (q_running, q_limit) = queues_guard
                .get(&queue_id)
                .map(|q| (q.running, q.max_concurrent.max(1)))
                .unwrap_or((true, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT));
            let active = active_count_in_queue(&tasks_guard, &queue_id);
            let start_now = !start_paused && q_running && active < q_limit;
            let stored_status = if start_paused {
                "paused"
            } else if start_now {
                "downloading"
            } else {
                "queued"
            };
            let dto_status = if start_paused {
                "paused"
            } else if start_now {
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
                expected_checksum: expected_checksum.clone(),
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
                media_selection_json: selection
                    .as_ref()
                    .and_then(|s| serde_json::to_string(s).ok()),
                last_attempt_at: start_now.then_some(now),
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                completion_action: TaskCompletionAction::None,
                is_live_recording: false,
                recorded_duration_secs: 0,
                server_last_modified: None,
                server_etag: None,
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
                last_attempt_at: start_now.then_some(now),
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                is_live_recording: false,
                recorded_duration_secs: 0,
                referer: referer_val,
                description: None,
                expected_checksum,
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
                awaiting_address_refresh: false,
                headers: adm_ipc::filter_non_sensitive_headers(&headers),
                segments: vec![],
            };
            tasks_guard.insert(
                task_id.clone(),
                TaskEntry {
                    status: dto.clone(),
                    headers: headers.clone(),
                    method: "GET".into(),
                    post_body_b64: None,
                    proxy_override: proxy_override.clone(),
                    max_connections: 8,
                    explicit_max_connections: None,
                    speed_limit_bps,
                    conflict_policy: None,
                    explicit_filename: true,
                    remux_backend: backend,
                    media_selection: selection.clone(),
                    server_last_modified: None,
                    server_etag: None,
                    next_retry_at: None,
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
                proxy_override,
                backend,
                selection,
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
