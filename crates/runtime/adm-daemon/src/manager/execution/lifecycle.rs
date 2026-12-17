use adm_core::{finalize_part_file, ConflictPolicy as CoreConflictPolicy};
use adm_ipc::{ConflictPolicy, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT};
use adm_store::AppSettings;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tracing::warn;

use crate::manager::post_process::CompletedTaskHook;
use crate::manager::queue::{active_count_in_queue, is_active_status};
use crate::manager::temp_paths::{find_existing_part_and_checkpoint, remove_task_temp_artifacts};
use crate::manager::DownloadManager;

pub(crate) fn is_completed_or_skipped_status(status: &str) -> bool {
    status.starts_with("completed") || status == "skipped"
}

impl DownloadManager {
    /// Gracefully stop an active Live Recording task so it immediately remuxes & saves all recorded fragments.
    pub async fn stop_live_recording(&self, task_id: &str) -> bool {
        let control = {
            let guard = self.tasks.read().await;
            let Some(entry) = guard.get(task_id) else {
                return false;
            };
            if entry.status.task_kind != "media" || !is_active_status(&entry.status.status) {
                return false;
            }
            entry.control.clone()
        };
        if let Some(ctrl) = control {
            ctrl.stop_and_save();
            true
        } else {
            false
        }
    }

    pub async fn pause_task(&self, task_id: &str) -> bool {
        self.pause_task_inner(task_id, true).await
    }

    pub(crate) async fn pause_task_inner(&self, task_id: &str, should_pump: bool) -> bool {
        let temp_dir = self.temp_download_dir().await;
        let mut pump_queue_id: Option<String> = None;
        let mut broadcast_dto = None;
        let mut discard_live_path: Option<PathBuf> = None;
        let paused = {
            let mut guard = self.tasks.write().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return false;
            };
            let was_active = is_active_status(&entry.status.status);
            let was_queued = entry.status.status == "queued";
            let was_quota_paused = entry.status.status == "quota_paused";
            let was_live = entry.status.is_live_recording;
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
            if stopped || was_active || was_queued || was_quota_paused {
                entry.launch_id = 0;
                entry.next_retry_at = None;
                entry.status.status = "paused".into();
                entry.status.speed_bps = 0;
                entry.status.active_workers = 0;
                if was_live {
                    discard_live_path = Some(PathBuf::from(&entry.status.output_path));
                }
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

        if let Some(p) = discard_live_path {
            remove_task_temp_artifacts(&p, temp_dir.as_deref());
        }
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

            if !entry_ref.status.ignore_quota && self.is_quota_exhausted_sync() {
                if entry_ref.status.status == "quota_paused" {
                    return false;
                }
                let entry = tasks_guard.get_mut(task_id).unwrap();
                entry.status.status = "quota_paused".into();
                entry.status.speed_bps = 0;
                entry.status.active_workers = 0;
                let _ = self.store.update_progress(
                    task_id,
                    entry.status.downloaded_bytes,
                    entry.status.total_bytes,
                    entry.status.total_splits,
                    "quota_paused",
                );
                let dto = entry.status.clone();
                drop(tasks_guard);
                drop(queues_guard);
                self.broadcast_task_progress(&dto);
                self.broadcast_quota_status().await;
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
            entry.next_retry_at = None;
            if entry.status.status.starts_with("failed") {
                entry.status.retry_count = 0;
            }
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
        let temp_dir = self.temp_download_dir().await;
        let _ = self.store.delete_task(task_id);
        let p = PathBuf::from(&entry.status.output_path);
        remove_task_temp_artifacts(&p, temp_dir.as_deref());
        if delete_file {
            let _ = std::fs::remove_file(&p);
        }
        self.on_task_terminal_for_mirror(task_id).await;
        if should_pump && was_active {
            self.pump_queue(&queue_id).await;
        }
        true
    }

    /// Remove ONLY completed/skipped tasks from memory & SQLite, preserving all unfinished tasks.
    /// Local files are preserved unless `delete_files` is explicitly `true`.
    pub async fn clear_completed_tasks(&self, delete_files: bool) -> usize {
        let removed: Vec<(String, crate::manager::TaskEntry)> = {
            let mut guard = self.tasks.write().await;
            let completed_ids: Vec<String> = guard
                .values()
                .filter(|e| is_completed_or_skipped_status(&e.status.status))
                .map(|e| e.status.task_id.clone())
                .collect();
            let mut out = Vec::with_capacity(completed_ids.len());
            for id in completed_ids {
                if let Some(entry) = guard.remove(&id) {
                    out.push((id, entry));
                }
            }
            out
        };
        let count = removed.len();
        self.finalize_batch_deleted_tasks(removed, delete_files).await;
        count
    }

    async fn finalize_batch_deleted_tasks(
        &self,
        removed: Vec<(String, crate::manager::TaskEntry)>,
        delete_files: bool,
    ) {
        if removed.is_empty() {
            return;
        }
        let ids: Vec<String> = removed.iter().map(|(id, _)| id.clone()).collect();
        let temp_dir = self.temp_download_dir().await;
        let _ = self.store.delete_tasks_batch(&ids);
        let has_mirrors = !self.pending_mirrors.lock().await.is_empty();
        for (task_id, entry) in removed {
            if let Some(ctrl) = entry.control {
                ctrl.cancel();
            }
            if let Some(flag) = entry.media_cancel {
                flag.store(true, Ordering::SeqCst);
            }
            for h in entry.abort_handles {
                h.abort();
            }
            let p = PathBuf::from(&entry.status.output_path);
            remove_task_temp_artifacts(&p, temp_dir.as_deref());
            if delete_files {
                let _ = std::fs::remove_file(&p);
            }
            if has_mirrors {
                self.on_task_terminal_for_mirror(&task_id).await;
            }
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
    /// policy (`AutoRename`, `Overwrite`, or `Skip`). Handles both pre-download conflicts (no `.admpart`)
    /// and post-download race conflicts (completed `.admpart` awaiting finalization).
    pub async fn resolve_conflict(&self, task_id: &str, policy: ConflictPolicy) -> bool {
        if policy == ConflictPolicy::Ask {
            return false;
        }

        let temp_dir = self.temp_download_dir().await;

        // Fast-path Skip: no further network traffic needed.
        if policy == ConflictPolicy::Skip {
            let (dto, qid) = {
                let mut guard = self.tasks.write().await;
                let Some(entry) = guard.get_mut(task_id) else {
                    return false;
                };
                if entry.status.status != "conflict" {
                    return false;
                }
                let out_path = PathBuf::from(&entry.status.output_path);
                remove_task_temp_artifacts(&out_path, temp_dir.as_deref());
                entry.conflict_policy = Some(ConflictPolicy::Skip);
                entry.status.status = "skipped".into();
                entry.status.speed_bps = 0;
                entry.status.active_workers = 0;
                let _ = self.store.update_completion(
                    task_id,
                    &entry.status.filename,
                    &entry.status.output_path,
                    0,
                    entry.status.total_bytes,
                    entry.status.total_splits,
                    "skipped",
                );
                (entry.status.clone(), entry.status.queue_id.clone())
            };
            self.on_task_terminal_for_mirror(task_id).await;
            self.broadcast_task_progress(&dto);
            self.pump_queue(&qid).await;
            return true;
        }

        // Check whether a completed `.admpart` (post-download race conflict without checkpoint)
        // can be finalized immediately without re-downloading.
        let post_download_finalized = {
            let mut guard = self.tasks.write().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return false;
            };
            if entry.status.status != "conflict" {
                return false;
            }
            entry.conflict_policy = Some(policy);
            let target_path = PathBuf::from(&entry.status.output_path);
            let (part_path, cp_path) =
                find_existing_part_and_checkpoint(&target_path, temp_dir.as_deref());
            if part_path.exists() && !cp_path.exists() {
                let core_policy = match policy {
                    ConflictPolicy::AutoRename => CoreConflictPolicy::AutoRename,
                    ConflictPolicy::Overwrite => CoreConflictPolicy::Overwrite,
                    ConflictPolicy::Skip => CoreConflictPolicy::Skip,
                    ConflictPolicy::Ask => CoreConflictPolicy::Ask,
                };
                match finalize_part_file(&part_path, &target_path, core_policy) {
                    Ok(outcome) => {
                        let bytes = std::fs::metadata(&outcome.final_path)
                            .map(|m| m.len())
                            .unwrap_or(entry.status.downloaded_bytes);
                        entry.status.output_path = outcome.final_path.display().to_string();
                        if let Some(name) = outcome.final_path.file_name().and_then(|n| n.to_str()) {
                            entry.status.filename = name.to_string();
                        }
                        entry.status.downloaded_bytes = bytes;
                        entry.status.total_bytes = Some(bytes);
                        entry.status.status = "completed".into();
                        entry.status.speed_bps = 0;
                        entry.status.active_workers = 0;
                        let _ = self.store.update_completion(
                            task_id,
                            &entry.status.filename,
                            &entry.status.output_path,
                            bytes,
                            Some(bytes),
                            entry.status.total_splits,
                            "completed",
                        );
                        let hook = CompletedTaskHook {
                            task_id: task_id.to_string(),
                            filename: entry.status.filename.clone(),
                            category: entry.status.category.clone(),
                            output_path: outcome.final_path,
                            completion_action: entry.status.completion_action,
                            expected_checksum: entry.status.expected_checksum.clone(),
                        };
                        Some((entry.status.clone(), entry.status.queue_id.clone(), hook))
                    }
                    Err(e) => {
                        warn!(task_id, error = %e, "post-download conflict finalize failed; falling back to resume");
                        None
                    }
                }
            } else {
                None
            }
        };

        if let Some((dto, qid, hook)) = post_download_finalized {
            self.on_task_terminal_for_mirror(task_id).await;
            self.broadcast_task_progress(&dto);
            self.pump_queue(&qid).await;
            self.check_queue_completion_action(&qid).await;
            let hook_mgr = self.clone();
            tokio::spawn(async move {
                hook_mgr.handle_task_completed_hooks(hook).await;
            });
            return true;
        }

        self.resume_task(task_id).await
    }
}
