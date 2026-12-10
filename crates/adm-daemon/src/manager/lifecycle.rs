use adm_ipc::{ConflictPolicy, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT};
use adm_store::AppSettings;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tracing::warn;

use super::queue::{active_count_in_queue, is_active_status};
use super::DownloadManager;

impl DownloadManager {
    pub async fn pause_task(&self, task_id: &str) -> bool {
        self.pause_task_inner(task_id, true).await
    }

    pub(crate) async fn pause_task_inner(&self, task_id: &str, should_pump: bool) -> bool {
        let mut pump_queue_id: Option<String> = None;
        let mut broadcast_dto = None;
        let paused = {
            let mut guard = self.tasks.write().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return false;
            };
            let was_active = is_active_status(&entry.status.status);
            let was_queued = entry.status.status == "queued";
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
            if stopped || was_active || was_queued {
                entry.launch_id = 0;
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
                broadcast_dto = Some(entry.status.clone());
                if should_pump && (was_active || stopped) {
                    pump_queue_id = Some(entry.status.queue_id.clone());
                }
                true
            } else {
                false
            }
        };

        if let Some(dto) = broadcast_dto {
            self.broadcast_task_progress(&dto);
        }
        if let Some(qid) = pump_queue_id {
            self.pump_queue(&qid).await;
        }
        paused
    }

    pub async fn stop_all_tasks(&self) {
        let ids: Vec<String> = self.tasks.read().await.keys().cloned().collect();
        for id in ids {
            self.pause_task_inner(&id, false).await;
        }
    }

    pub async fn resume_task(&self, task_id: &str) -> bool {
        let default_policy = self.settings().await.conflict_policy;
        let (launch_spec, broadcast_dto) = {
            let queues_guard = self.queues.read().await;
            let mut tasks_guard = self.tasks.write().await;
            let Some(entry_ref) = tasks_guard.get(task_id) else {
                return false;
            };
            if is_active_status(&entry_ref.status.status)
                || entry_ref.status.status.starts_with("completed")
                || entry_ref.status.status == "skipped"
            {
                return false;
            }

            let queue_id = entry_ref.status.queue_id.clone();
            let (q_running, q_limit) = queues_guard
                .get(&queue_id)
                .map(|q| (q.running, q.max_concurrent.max(1)))
                .unwrap_or((true, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT));
            let active = active_count_in_queue(&tasks_guard, &queue_id);
            let can_start = q_running && active < q_limit;

            let entry = tasks_guard.get_mut(task_id).unwrap();
            if can_start {
                let spec = self.prepare_entry_launch(entry, default_policy);
                (Some(spec), Some(entry.status.clone()))
            } else {
                entry.status.status = "queued".into();
                entry.status.speed_bps = 0;
                entry.status.active_workers = 0;
                let _ = self.store.update_progress(
                    task_id,
                    entry.status.downloaded_bytes,
                    entry.status.total_bytes,
                    entry.status.total_splits,
                    "queued",
                );
                (None, Some(entry.status.clone()))
            }
        };

        if let Some(dto) = broadcast_dto {
            self.broadcast_task_progress(&dto);
        }
        if let Some(spec) = launch_spec {
            self.dispatch_launch(spec).await;
        }
        true
    }

    pub async fn delete_task(&self, task_id: &str, delete_file: bool) -> bool {
        self.delete_task_inner(task_id, delete_file, true).await
    }

    async fn delete_task_inner(
        &self,
        task_id: &str,
        delete_file: bool,
        should_pump: bool,
    ) -> bool {
        let removed = self.tasks.write().await.remove(task_id);
        let Some(entry) = removed else {
            return false;
        };
        let was_active = is_active_status(&entry.status.status);
        let queue_id = entry.status.queue_id.clone();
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
        let _ = std::fs::remove_file(adm_core::part_path_for(&p));
        let _ = std::fs::remove_dir_all(adm_media::default_media_work_dir(&p));
        if delete_file {
            let _ = std::fs::remove_file(&p);
        }
        if should_pump && was_active {
            self.pump_queue(&queue_id).await;
        }
        true
    }

    pub async fn delete_all_tasks(&self) {
        self.delete_all_tasks_with_files(false).await;
    }

    pub async fn delete_all_tasks_with_files(&self, delete_files: bool) {
        let ids: Vec<String> = self.tasks.read().await.keys().cloned().collect();
        for id in ids {
            self.delete_task_inner(&id, delete_files, false).await;
        }
    }

    pub async fn set_global_speed_limiter(&self, enabled: bool, limit_kbps: u64) -> AppSettings {
        let snapshot = {
            let mut cfg = self.settings.write().await;
            cfg.speed_limiter_enabled = enabled;
            cfg.global_speed_limit_kbps = limit_kbps;
            cfg.clone()
        };
        if let Err(e) = self.store.save_settings(&snapshot) {
            warn!(error = %e, "failed to persist speed limiter settings");
        }
        let rate_bps = (limit_kbps > 0).then_some(limit_kbps * 1024);
        self.global_limiter.set_rate(rate_bps).await;
        self.global_limiter.set_enabled(enabled);
        snapshot
    }

    pub async fn set_task_speed_limit(&self, task_id: &str, rate_bps: Option<u64>) -> bool {
        let normalized = rate_bps.filter(|&r| r > 0);
        let control = {
            let mut guard = self.tasks.write().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return false;
            };
            entry.speed_limit_bps = normalized;
            entry.status.speed_limit_bps = normalized;
            entry.control.clone()
        };
        if let Some(ctrl) = control {
            ctrl.set_speed_limit(normalized).await;
        }
        if let Err(e) = self.store.update_task_speed_limit(task_id, normalized) {
            warn!(task_id, error = %e, "failed to persist per-task speed limit");
        }
        true
    }

    /// Resolve a task paused in `"conflict"` state under `ConflictPolicy::Ask` by applying a concrete
    /// policy (`AutoRename`, `Overwrite`, or `Skip`) and resuming it through the queue scheduler.
    pub async fn resolve_conflict(&self, task_id: &str, policy: ConflictPolicy) -> bool {
        if policy == ConflictPolicy::Ask {
            return false;
        }
        {
            let mut guard = self.tasks.write().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return false;
            };
            if entry.status.status != "conflict" {
                return false;
            }
            entry.conflict_policy = Some(policy);
        }
        self.resume_task(task_id).await
    }
}
