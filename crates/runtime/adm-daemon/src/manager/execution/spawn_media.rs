use adm_ipc::{
    MediaProbeResultDto, MediaSelectionDto, MediaVariantDto, TaskCompletionAction, TaskStatusDto,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, MAIN_QUEUE_ID,
};
use adm_media::RemuxBackend;
use adm_store::{unix_now, StoredTask};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;
use uuid::Uuid;

use crate::manager::queue::active_count_in_queue;
use crate::manager::title::{self, media_mp4_name};
use crate::manager::{DownloadManager, TaskEntry};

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
    pub completion_action: Option<TaskCompletionAction>,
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
            completion_action: None,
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
            completion_action,
        } = params;

        let speed_limit_bps = speed_limit_bps.filter(|&r| r > 0);
        let mut headers = headers;
        let open_publish_draft_on_complete = headers
            .keys()
            .find(|k| k.eq_ignore_ascii_case("x-adm-publish-draft-on-complete"))
            .cloned()
            .and_then(|k| headers.remove(&k))
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));
        let mut filename = crate::manager::offers::sanitize_task_filename(
            &self
                .resolve_media_filename(&manifest_url, &filename, &headers)
                .await,
        );
        let chosen_dir = save_dir_override.as_ref().map(|dir| dir.display().to_string());
        let mut category_override = category_override;
        let task_id = Uuid::new_v4().to_string();
        let plugin_subdir = self
            .apply_before_download_plugins(
                &task_id,
                &manifest_url,
                &mut filename,
                &mut headers,
                &mut category_override,
            )
            .await;
        crate::manager::plugins::strip_internal_adm_headers(&mut headers);
        let (category, base_dir) = self
            .resolve_category_and_dir_with_overrides(
                &manifest_url,
                &filename,
                "media",
                category_override,
                save_dir_override,
            )
            .await;
        let dir = match plugin_subdir {
            Some(sub) => base_dir.join(sub),
            None => base_dir,
        };
        if let Some(dir) = chosen_dir.as_deref() {
            self.remember_download_dir(dir).await;
        }
        let output_path = dir.join(&filename);
        let resolved_queue = match queue_id.as_deref() {
            Some(sel) => self
                .resolve_queue_id(sel)
                .await
                .unwrap_or_else(|| MAIN_QUEUE_ID.to_string()),
            None => MAIN_QUEUE_ID.to_string(),
        };
        let completion_action = completion_action.unwrap_or_default();
        let now = unix_now();
        let quota_exhausted = self.is_quota_exhausted_sync();

        let (launch_media, dto, was_quota_paused) = {
            let queues_guard = self.queues.read().await;
            let queue_id = if queues_guard.contains_key(&resolved_queue) {
                resolved_queue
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
            let would_start = !start_paused && q_running && active < q_limit;
            let quota_blocked = would_start && quota_exhausted;
            let start_now = would_start && !quota_blocked;
            let stored_status = if start_paused {
                "paused"
            } else if quota_blocked {
                "quota_paused"
            } else if start_now {
                "downloading"
            } else {
                "queued"
            };
            let dto_status = if start_paused {
                "paused"
            } else if quota_blocked {
                "quota_paused"
            } else if start_now {
                "fetching manifest"
            } else {
                "queued"
            };
            let launch_id = if start_now { self.next_seq() } else { 0 };
            let cancel_flag = start_now.then(|| Arc::new(AtomicBool::new(false)));
            let quota_exempt = Arc::new(AtomicBool::new(false));
            let live_bytes = Arc::new(AtomicU64::new(0));
            let control = start_now.then(|| {
                self.build_task_control(speed_limit_bps, quota_exempt.clone(), live_bytes.clone())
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
                completion_action,
                is_live_recording: false,
                recorded_duration_secs: 0,
                server_last_modified: None,
                server_etag: None,
                subtitle_attachments_json: selection
                    .as_ref()
                    .and_then(|s| s.subtitle_attachments.as_ref())
                    .and_then(|a| serde_json::to_string(a).ok()),
                open_publish_draft_on_complete,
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
                completion_action,
                created_at: now,
                last_attempt_at: start_now.then_some(now),
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                is_live_recording: false,
                recorded_duration_secs: 0,
                server_last_modified: None,
                referer: referer_val,
                description: None,
                expected_checksum,
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
                awaiting_address_refresh: false,
                headers: adm_ipc::filter_non_sensitive_headers(&headers),
                segments: vec![],
                protocol_label: None,
                probe_summary: None,
                trace_logs: vec![],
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
                    subtitle_attachments: selection
                        .as_ref()
                        .and_then(|s| s.subtitle_attachments.clone()),
                    open_publish_draft_on_complete,
                    server_last_modified: None,
                    server_etag: None,
                    next_retry_at: None,
                    created_at: now,
                    launch_id,
                    quota_exempt,
                    live_bytes,
                    control: control.clone(),
                    media_cancel: cancel_flag.clone(),
                    abort_handles: vec![],
                },
            );
            let launch = cancel_flag.zip(control).map(|(f, c)| (f, c, launch_id));
            (launch, dto, quota_blocked)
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
            if was_quota_paused {
                self.broadcast_quota_status().await;
            }
        }
        task_id
    }
}
