use adm_ipc::{
    ConflictPolicy, SubtitleAttachmentsConfigDto, TaskCompletionAction, TaskStatusDto,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, MAIN_QUEUE_ID,
};
use adm_media::RemuxBackend;
use adm_store::{unix_now, StoredTask};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;
use tracing::{info, warn};
use uuid::Uuid;

use crate::manager::prefetch::{stage_prefetch_handoff, PrefetchHandoff};
use crate::manager::queue::active_count_in_queue;
use crate::manager::temp_paths::has_existing_part_artifact;
use crate::manager::title::is_media_manifest_url;
use crate::manager::{DownloadManager, TaskEntry};

pub struct FileDownloadParams {
    pub url: String,
    pub filename: String,
    pub has_explicit_filename: bool,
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
    pub expected_checksum: Option<String>,
    pub description: Option<String>,
    pub proxy_override: Option<String>,
    pub completion_action: Option<TaskCompletionAction>,
    pub(crate) prefetch_handoff: Option<PrefetchHandoff>,
    pub subtitle_attachments: Option<SubtitleAttachmentsConfigDto>,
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
            has_explicit_filename: true,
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
            expected_checksum: None,
            description: None,
            proxy_override: None,
            completion_action: None,
            prefetch_handoff: None,
            subtitle_attachments: None,
        })
        .await
    }

    pub async fn spawn_file_download_params(&self, params: FileDownloadParams) -> String {
        if self.is_plugin_managed_transfer(&params.url, &params.headers) {
            return self
                .spawn_media_download_params(
                    crate::manager::spawn_media::MediaDownloadParams {
                        manifest_url: params.url,
                        filename: params.filename,
                        headers: params.headers,
                        backend: RemuxBackend::Auto,
                        speed_limit_bps: params.speed_limit_bps,
                        category_override: params.category_override,
                        save_dir_override: params.save_dir_override,
                        queue_id: params.queue_id,
                        start_paused: params.start_paused,
                        expected_checksum: params.expected_checksum,
                        selection: None,
                        proxy_override: params.proxy_override,
                        completion_action: params.completion_action,
                    },
                )
                .await;
        }
        let FileDownloadParams {
            url,
            filename,
            has_explicit_filename,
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
            expected_checksum,
            description,
            proxy_override,
            completion_action,
            prefetch_handoff,
            subtitle_attachments,
        } = params;
        let mut headers = headers;
        let open_publish_draft_on_complete = headers
            .keys()
            .find(|k| k.eq_ignore_ascii_case("x-adm-publish-draft-on-complete"))
            .cloned()
            .and_then(|k| headers.remove(&k))
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));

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
                .spawn_media_download_params(crate::manager::spawn_media::MediaDownloadParams {
                    manifest_url: url,
                    filename: resolved_name,
                    headers,
                    backend: RemuxBackend::Auto,
                    speed_limit_bps: speed_limit_bps.filter(|&r| r > 0),
                    category_override,
                    save_dir_override,
                    queue_id,
                    start_paused,
                    expected_checksum,
                    selection: None,
                    proxy_override,
                    completion_action,
                })
                .await;
        }

        let chosen_dir = save_dir_override.as_ref().map(|dir| dir.display().to_string());
        let mut filename = crate::manager::offers::sanitize_task_filename(&filename);
        let mut category_override = category_override;
        let task_id = Uuid::new_v4().to_string();
        let plugin_subdir = self
            .apply_before_download_plugins(
                &task_id,
                &url,
                &mut filename,
                &mut headers,
                &mut category_override,
            )
            .await;
        crate::manager::plugins::strip_internal_adm_headers(&mut headers);
        let speed_limit_bps = speed_limit_bps.filter(|&r| r > 0);
        let effective_conns = self
            .resolve_effective_connections(&url, explicit_max_connections)
            .await;
        let (category, base_dir) = self
            .resolve_category_and_dir_with_overrides(
                &url,
                &filename,
                "file",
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
        let effective_policy = conflict_policy.unwrap_or(self.settings().await.conflict_policy);
        let temp_dir = self.temp_download_dir().await;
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

        let (launch_control, dto, final_filename, final_output_path, was_quota_paused) = {
            let queues_guard = self.queues.read().await;
            let queue_id = if queues_guard.contains_key(&resolved_queue) {
                resolved_queue
            } else {
                MAIN_QUEUE_ID.to_string()
            };
            let mut tasks_guard = self.tasks.write().await;

            // Prevent concurrent same-name tasks from writing into the same `.admpart` file
            // when AutoRename is active by pre-reserving a unique target path.
            let mut target_path = output_path;
            if effective_policy == ConflictPolicy::AutoRename {
                let active_paths: std::collections::HashSet<&str> = tasks_guard
                    .values()
                    .filter(|e| {
                        crate::manager::queue::is_active_status(&e.status.status)
                            || e.status.status == "queued"
                    })
                    .map(|e| e.status.output_path.as_str())
                    .collect();
                let mut candidate = target_path.clone();
                let mut suffix = 1u32;
                while (has_explicit_filename
                    && (candidate.exists()
                        || has_existing_part_artifact(&candidate, temp_dir.as_deref())))
                    || active_paths.contains(candidate.to_string_lossy().as_ref())
                {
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

            let initial_downloaded_bytes = match prefetch_handoff.as_ref() {
                Some(h) if stage_prefetch_handoff(h, &url, &target_path, temp_dir.as_deref()) => {
                    h.buffered_bytes
                }
                _ => 0,
            };

            let queue_order = self.store.next_queue_order(&queue_id).unwrap_or(1);
            let (q_running, q_limit) = queues_guard
                .get(&queue_id)
                .map(|q| (q.running, q.max_concurrent.max(1)))
                .unwrap_or((true, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT));
            let active = active_count_in_queue(&tasks_guard, &queue_id);
            let would_start = !start_paused && q_running && active < q_limit;
            let quota_blocked = would_start && quota_exhausted;
            let start_now = would_start && !quota_blocked;
            let initial_status = if start_paused {
                "paused"
            } else if quota_blocked {
                "quota_paused"
            } else if start_now {
                "downloading"
            } else {
                "queued"
            };
            let launch_id = if start_now { self.next_seq() } else { 0 };
            let quota_exempt = Arc::new(AtomicBool::new(false));
            let live_bytes = Arc::new(AtomicU64::new(initial_downloaded_bytes));
            let control = start_now.then(|| {
                self.build_task_control(speed_limit_bps, quota_exempt.clone(), live_bytes.clone())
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
                downloaded_bytes: initial_downloaded_bytes,
                total_bytes: known_total_bytes,
                total_splits: 0,
                max_connections: effective_conns,
                speed_limit_bps,
                headers: headers.clone(),
                method: normalized_method.clone(),
                post_body_b64: post_body_b64.clone(),
                referer: referer_val.clone(),
                description: description.clone(),
                expected_checksum: expected_checksum.clone(),
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
                media_selection_json: None,
                last_attempt_at: start_now.then_some(now),
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                completion_action,
                is_live_recording: false,
                recorded_duration_secs: 0,
                server_last_modified: None,
                server_etag: None,
                subtitle_attachments_json: subtitle_attachments
                    .as_ref()
                    .and_then(|a| serde_json::to_string(a).ok()),
                open_publish_draft_on_complete,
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
                downloaded_bytes: initial_downloaded_bytes,
                total_bytes: known_total_bytes,
                speed_bps: 0,
                active_workers: 0,
                total_splits: 0,
                status: initial_status.into(),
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
                description,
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
                    method: normalized_method.clone(),
                    post_body_b64: post_body_b64.clone(),
                    proxy_override: proxy_override.clone(),
                    max_connections: effective_conns,
                    explicit_max_connections,
                    speed_limit_bps,
                    conflict_policy,
                    explicit_filename: has_explicit_filename,
                    remux_backend: RemuxBackend::Auto,
                    media_selection: None,
                    subtitle_attachments,
                    open_publish_draft_on_complete,
                    server_last_modified: None,
                    server_etag: None,
                    next_retry_at: None,
                    created_at: now,
                    launch_id,
                    quota_exempt,
                    live_bytes,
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
                quota_blocked,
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
                proxy_override,
                effective_conns,
                speed_limit_bps,
                effective_policy,
                !has_explicit_filename,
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
