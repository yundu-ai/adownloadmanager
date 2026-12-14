use adm_core::DownloadControl;
use adm_ipc::{
    is_active_task_status, ConflictPolicy, Envelope, MediaSelectionDto, MessageBody, QueueDto,
    QueueType, TaskStatusDto, MAIN_QUEUE_ID,
};
use adm_media::RemuxBackend;
use adm_store::unix_now;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::time::Instant;

use crate::manager::{is_media_manifest_url, DownloadManager, TaskEntry};

pub(crate) fn is_active_status(status: &str) -> bool {
    is_active_task_status(status)
}

pub(crate) fn active_count_in_queue(
    tasks: &HashMap<String, TaskEntry>,
    queue_id: &str,
) -> usize {
    tasks
        .values()
        .filter(|e| e.status.queue_id == queue_id && is_active_status(&e.status.status))
        .count()
}

pub(crate) enum LaunchSpec {
    File {
        task_id: String,
        url: String,
        filename: String,
        output_path: PathBuf,
        headers: HashMap<String, String>,
        method: String,
        post_body_b64: Option<String>,
        proxy_override: Option<String>,
        explicit_max_connections: Option<usize>,
        speed_limit_bps: Option<u64>,
        conflict_policy: ConflictPolicy,
        allow_probe_filename_override: bool,
        control: DownloadControl,
        launch_id: u64,
    },
    Media {
        task_id: String,
        manifest_url: String,
        output_path: PathBuf,
        headers: HashMap<String, String>,
        proxy_override: Option<String>,
        backend: RemuxBackend,
        selection: Option<MediaSelectionDto>,
        cancel_flag: Arc<AtomicBool>,
        control: DownloadControl,
        launch_id: u64,
    },
}

impl DownloadManager {
    pub(crate) fn broadcast_task_progress(&self, st: &TaskStatusDto) {
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::TaskProgress {
                task_id: st.task_id.clone(),
                url: st.url.clone(),
                filename: st.filename.clone(),
                output_path: st.output_path.clone(),
                downloaded_bytes: st.downloaded_bytes,
                total_bytes: st.total_bytes,
                speed_bps: st.speed_bps,
                active_workers: st.active_workers,
                total_splits: st.total_splits,
                status: st.status.clone(),
                is_live_recording: st.is_live_recording,
                recorded_duration_secs: st.recorded_duration_secs,
                segments: st.segments.clone(),
            },
        ));
    }

    pub(crate) fn broadcast_queue_list(&self, queues: Vec<QueueDto>) {
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::QueueList { queues },
        ));
    }

    pub(crate) async fn dispatch_launch(&self, spec: LaunchSpec) {
        match spec {
            LaunchSpec::File {
                task_id,
                url,
                filename,
                output_path,
                headers,
                method,
                post_body_b64,
                proxy_override,
                explicit_max_connections,
                speed_limit_bps,
                conflict_policy,
                allow_probe_filename_override,
                control,
                launch_id,
            } => {
                let effective_conns = self
                    .resolve_effective_connections(&url, explicit_max_connections)
                    .await;
                self.launch_file_worker(
                    task_id,
                    url,
                    filename,
                    output_path,
                    headers,
                    method,
                    post_body_b64,
                    proxy_override,
                    effective_conns,
                    speed_limit_bps,
                    conflict_policy,
                    allow_probe_filename_override,
                    control,
                    launch_id,
                );
            }
            LaunchSpec::Media {
                task_id,
                manifest_url,
                output_path,
                headers,
                proxy_override,
                backend,
                selection,
                cancel_flag,
                control,
                launch_id,
            } => self.launch_media_worker(
                task_id,
                manifest_url,
                output_path,
                headers,
                proxy_override,
                backend,
                selection,
                cancel_flag,
                control,
                launch_id,
            ),
        }
    }

    pub(crate) fn prepare_entry_launch(
        &self,
        entry: &mut TaskEntry,
        default_policy: ConflictPolicy,
    ) -> LaunchSpec {
        let launch_id = self.next_seq();
        entry.launch_id = launch_id;
        entry.next_retry_at = None;
        entry.status.last_attempt_at = Some(unix_now());
        entry.abort_handles.clear();
        entry
            .live_bytes
            .store(entry.status.downloaded_bytes, std::sync::atomic::Ordering::Relaxed);

        if entry.status.task_kind == "media" || is_media_manifest_url(&entry.status.url) {
            let cancel_flag = Arc::new(AtomicBool::new(false));
            let control = self.build_task_control(
                entry.speed_limit_bps,
                entry.quota_exempt.clone(),
                entry.live_bytes.clone(),
            );
            entry.control = Some(control.clone());
            entry.media_cancel = Some(cancel_flag.clone());
            entry.status.task_kind = "media".into();
            entry.status.status = "fetching manifest".into();
            let _ = self.store.update_progress(
                &entry.status.task_id,
                entry.status.downloaded_bytes,
                entry.status.total_bytes,
                entry.status.total_splits,
                "downloading",
            );
            LaunchSpec::Media {
                task_id: entry.status.task_id.clone(),
                manifest_url: entry.status.url.clone(),
                output_path: PathBuf::from(&entry.status.output_path),
                headers: entry.headers.clone(),
                proxy_override: entry.proxy_override.clone(),
                backend: entry.remux_backend,
                selection: entry.media_selection.clone(),
                cancel_flag,
                control,
                launch_id,
            }
        } else {
            let control = self.build_task_control(
                entry.speed_limit_bps,
                entry.quota_exempt.clone(),
                entry.live_bytes.clone(),
            );
            entry.media_cancel = None;
            entry.control = Some(control.clone());
            entry.status.status = "downloading".into();
            let _ = self.store.update_progress(
                &entry.status.task_id,
                entry.status.downloaded_bytes,
                entry.status.total_bytes,
                entry.status.total_splits,
                "downloading",
            );
            LaunchSpec::File {
                task_id: entry.status.task_id.clone(),
                url: entry.status.url.clone(),
                filename: entry.status.filename.clone(),
                output_path: PathBuf::from(&entry.status.output_path),
                headers: entry.headers.clone(),
                method: entry.method.clone(),
                post_body_b64: entry.post_body_b64.clone(),
                proxy_override: entry.proxy_override.clone(),
                explicit_max_connections: entry.explicit_max_connections,
                speed_limit_bps: entry.speed_limit_bps,
                conflict_policy: entry.conflict_policy.unwrap_or(default_policy),
                allow_probe_filename_override: !entry.explicit_filename
                    && entry.status.downloaded_bytes == 0,
                control,
                launch_id,
            }
        }
    }

    /// Resolve a queue selector by exact `queue_id`, case-insensitive `queue_id`, or case-insensitive `name`.
    pub(crate) async fn resolve_queue_id(&self, selector: &str) -> Option<String> {
        let needle = selector.trim();
        if needle.is_empty() {
            return None;
        }
        let guard = self.queues.read().await;
        if guard.contains_key(needle) {
            return Some(needle.to_string());
        }
        guard
            .values()
            .find(|q| q.queue_id.eq_ignore_ascii_case(needle))
            .or_else(|| guard.values().find(|q| q.name.eq_ignore_ascii_case(needle)))
            .map(|q| q.queue_id.clone())
    }

    pub async fn list_queues_snapshot(&self) -> Vec<QueueDto> {
        let guard = self.queues.read().await;
        let mut out: Vec<QueueDto> = guard.values().cloned().collect();
        out.sort_by(|a, b| {
            let a_main = a.queue_id != MAIN_QUEUE_ID;
            let b_main = b.queue_id != MAIN_QUEUE_ID;
            a_main.cmp(&b_main).then_with(|| a.queue_id.cmp(&b.queue_id))
        });
        out
    }

    pub async fn pump_queue(&self, queue_id: &str) {
        self.pump_queue_inner(queue_id, false).await;
    }

    pub(crate) async fn pump_queue_inner(&self, queue_id: &str, ignore_running_flag: bool) {
        let default_policy = self.settings().await.conflict_policy;
        let now = Instant::now();
        let mut to_launch: Vec<(TaskStatusDto, LaunchSpec)> = Vec::new();
        {
            let queues_guard = self.queues.read().await;
            let Some(queue) = queues_guard.get(queue_id) else {
                return;
            };
            if !ignore_running_flag && !queue.running {
                return;
            }
            let effective_default_policy = if queue.queue_type == QueueType::Sync {
                ConflictPolicy::Overwrite
            } else {
                default_policy
            };
            let max_concurrent = queue.max_concurrent.max(1);
            let mut tasks_guard = self.tasks.write().await;
            let active = active_count_in_queue(&tasks_guard, queue_id);
            if active >= max_concurrent {
                return;
            }
            let slots = max_concurrent - active;

            let quota_exhausted = self.is_quota_exhausted_sync();
            let mut candidates: Vec<(i64, i64, String)> = tasks_guard
                .values()
                .filter(|e| {
                    e.status.queue_id == queue_id
                        && e.status.status == "queued"
                        && (!quota_exhausted || e.status.ignore_quota)
                        && e.next_retry_at.is_none_or(|retry_at| retry_at <= now)
                })
                .map(|e| (e.status.queue_order, e.created_at, e.status.task_id.clone()))
                .collect();
            candidates.sort();

            for (_, _, tid) in candidates.into_iter().take(slots) {
                if let Some(entry) = tasks_guard.get_mut(&tid) {
                    let spec = self.prepare_entry_launch(entry, effective_default_policy);
                    to_launch.push((entry.status.clone(), spec));
                }
            }
        }

        for (status_dto, spec) in to_launch {
            self.broadcast_task_progress(&status_dto);
            self.dispatch_launch(spec).await;
        }
    }

    pub async fn update_queue(
        &self,
        queue_id: &str,
        max_concurrent: usize,
    ) -> Option<Vec<QueueDto>> {
        let limit = max_concurrent.max(1);
        {
            let mut queues_guard = self.queues.write().await;
            let queue = queues_guard.get_mut(queue_id)?;
            queue.max_concurrent = limit;
        }
        let _ = self.store.update_queue_max_concurrent(queue_id, limit);
        self.pump_queue(queue_id).await;
        let snapshot = self.list_queues_snapshot().await;
        self.broadcast_queue_list(snapshot.clone());
        Some(snapshot)
    }

    pub async fn stop_queue(&self, queue_id: &str) -> Option<Vec<QueueDto>> {
        let resolved_id = self.resolve_queue_id(queue_id).await?;
        let queue_id = resolved_id.as_str();
        let queue_name = {
            let mut queues_guard = self.queues.write().await;
            let queue = queues_guard.get_mut(queue_id)?;
            queue.running = false;
            queue.name.clone()
        };
        self.cancel_power_actions_for_queue(queue_id, Some(&queue_name));
        let _ = self.store.set_queue_running(queue_id, false);

        let active_ids: Vec<String> = {
            let tasks_guard = self.tasks.read().await;
            tasks_guard
                .values()
                .filter(|e| e.status.queue_id == queue_id && is_active_status(&e.status.status))
                .map(|e| e.status.task_id.clone())
                .collect()
        };
        for tid in active_ids {
            self.pause_task_inner(&tid, false).await;
        }

        let snapshot = self.list_queues_snapshot().await;
        self.broadcast_queue_list(snapshot.clone());
        Some(snapshot)
    }

    pub async fn start_queue(&self, queue_id: &str) -> Option<Vec<QueueDto>> {
        let resolved_id = self.resolve_queue_id(queue_id).await?;
        let queue_id = resolved_id.as_str();
        let queue_type = {
            let mut queues_guard = self.queues.write().await;
            let queue = queues_guard.get_mut(queue_id)?;
            queue.running = true;
            queue.queue_type
        };
        let _ = self.store.set_queue_running(queue_id, true);

        if queue_type == QueueType::Sync {
            let _ = self.sync_queue_now(queue_id).await;
            self.pump_queue(queue_id).await;
            let snapshot = self.list_queues_snapshot().await;
            self.broadcast_queue_list(snapshot.clone());
            return Some(snapshot);
        }

        let mut requeued_dtos = Vec::new();
        {
            let mut tasks_guard = self.tasks.write().await;
            for entry in tasks_guard.values_mut() {
                if entry.status.queue_id == queue_id && entry.status.status == "paused" {
                    entry.status.status = "queued".into();
                    entry.status.speed_bps = 0;
                    entry.status.active_workers = 0;
                    entry.next_retry_at = None;
                    let _ = self.store.update_progress(
                        &entry.status.task_id,
                        entry.status.downloaded_bytes,
                        entry.status.total_bytes,
                        entry.status.total_splits,
                        "queued",
                    );
                    requeued_dtos.push(entry.status.clone());
                }
            }
        }
        for dto in &requeued_dtos {
            self.broadcast_task_progress(dto);
        }

        self.pump_queue(queue_id).await;
        let snapshot = self.list_queues_snapshot().await;
        self.broadcast_queue_list(snapshot.clone());
        Some(snapshot)
    }
}
