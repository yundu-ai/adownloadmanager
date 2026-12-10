use adm_ipc::{filter_non_sensitive_headers, ConflictPolicy, TaskCompletionAction};
use adm_store::{resolve_category_dir, unix_now, StoredTask};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tracing::warn;

use super::queue::is_active_status;
use super::{DownloadManager, TaskEntry};

pub struct UpdateTaskPropertiesInput {
    pub task_id: String,
    pub url: Option<String>,
    pub filename: Option<String>,
    pub referer: Option<String>,
    pub description: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub speed_limit_bps: Option<Option<u64>>,
    pub expected_checksum: Option<String>,
}

impl DownloadManager {
    pub async fn open_task_file(&self, task_id: &str) -> Result<(), String> {
        let path = {
            let guard = self.tasks.read().await;
            let entry = guard
                .get(task_id)
                .ok_or_else(|| format!("task '{task_id}' not found"))?;
            PathBuf::from(&entry.status.output_path)
        };
        self.platform.open_file(&path).map_err(|e| e.to_string())
    }

    pub async fn reveal_task_in_folder(&self, task_id: &str) -> Result<(), String> {
        let path = {
            let guard = self.tasks.read().await;
            let entry = guard
                .get(task_id)
                .ok_or_else(|| format!("task '{task_id}' not found"))?;
            PathBuf::from(&entry.status.output_path)
        };
        self.platform
            .reveal_in_folder(&path)
            .map_err(|e| e.to_string())
    }

    pub async fn set_task_completion_action(
        &self,
        task_id: &str,
        action: TaskCompletionAction,
    ) -> bool {
        let dto = {
            let mut guard = self.tasks.write().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return false;
            };
            entry.status.completion_action = action;
            entry.status.clone()
        };
        if let Err(e) = self.store.update_task_completion_action(task_id, action) {
            warn!(task_id, error = %e, "failed to persist task completion_action");
        }
        self.broadcast_task_progress(&dto);
        true
    }

    pub async fn update_task_properties(
        &self,
        req: UpdateTaskPropertiesInput,
    ) -> Result<(), String> {
        let (control_update, dto, stored) = {
            let mut guard = self.tasks.write().await;
            let entry = guard
                .get_mut(&req.task_id)
                .ok_or_else(|| format!("task '{}' not found", req.task_id))?;

            if let Some(url) = req.url.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                if url != entry.status.url && entry.status.task_kind != "media" {
                    let p = PathBuf::from(&entry.status.output_path);
                    super::refresh::relax_checkpoint_validators_for_refresh(&p, &url);
                }
                entry.status.url = url;
            }
            if let Some(raw_name) = req
                .filename
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                let new_name = super::offers::sanitize_task_filename(&raw_name);
                if new_name != entry.status.filename {
                    if is_active_status(&entry.status.status) {
                        return Err("cannot rename an actively downloading task".into());
                    }
                    let old_path = PathBuf::from(&entry.status.output_path);
                    let new_path = old_path
                        .parent()
                        .map(|p| p.join(&new_name))
                        .unwrap_or_else(|| PathBuf::from(&new_name));
                    if old_path != new_path && old_path.exists() {
                        if new_path.exists() {
                            return Err(format!(
                                "target file already exists: {}",
                                new_path.display()
                            ));
                        }
                        move_file_best_effort(&old_path, &new_path)?;
                    }
                    if old_path != new_path && entry.status.task_kind == "media" {
                        let old_work = adm_media::default_media_work_dir(&old_path);
                        let new_work = adm_media::default_media_work_dir(&new_path);
                        if old_work.exists() && !new_work.exists() {
                            let _ = std::fs::rename(&old_work, &new_work);
                        }
                    }
                    entry.status.output_path = new_path.display().to_string();
                    entry.status.filename = new_name;
                }
            }
            if let Some(headers) = req.headers {
                entry.headers = headers;
            }
            if let Some(referer) = req.referer {
                let trimmed = referer.trim().to_string();
                if trimmed.is_empty() {
                    entry.status.referer = None;
                    entry.headers.retain(|k, _| !k.eq_ignore_ascii_case("referer"));
                } else {
                    entry.status.referer = Some(trimmed.clone());
                    entry.headers.insert("Referer".into(), trimmed);
                }
            }
            entry.status.headers = filter_non_sensitive_headers(&entry.headers);
            if let Some(desc) = req.description {
                let trimmed = desc.trim().to_string();
                entry.status.description = (!trimmed.is_empty()).then_some(trimmed);
            }
            if let Some(expected) = req.expected_checksum {
                let trimmed = expected.trim().to_string();
                entry.status.expected_checksum = (!trimmed.is_empty()).then_some(trimmed);
            }
            let mut control_update = None;
            if let Some(rate_opt) = req.speed_limit_bps {
                let normalized = rate_opt.filter(|&r| r > 0);
                entry.speed_limit_bps = normalized;
                entry.status.speed_limit_bps = normalized;
                if let Some(ctrl) = entry.control.clone() {
                    control_update = Some((ctrl, normalized));
                }
            }

            (
                control_update,
                entry.status.clone(),
                entry_to_stored_task(entry),
            )
        };

        if let Some((ctrl, rate)) = control_update {
            ctrl.set_speed_limit(rate).await;
        }
        if let Err(e) = self.store.upsert_task(&stored) {
            warn!(task_id = %req.task_id, error = %e, "failed to persist updated task properties");
        }
        self.broadcast_task_progress(&dto);
        Ok(())
    }

    pub async fn move_task(
        &self,
        task_id: &str,
        category: Option<String>,
        queue_id: Option<String>,
    ) -> Result<(), String> {
        let base_dir = PathBuf::from(self.settings().await.download_dir);
        let categories = self.list_categories();

        let (old_queue_to_pump, new_queue_to_pump, dto, stored) = {
            let queues_guard = self.queues.read().await;
            if let Some(ref target_qid) = queue_id {
                if !queues_guard.contains_key(target_qid) {
                    return Err(format!("unknown queue_id: {target_qid}"));
                }
            }

            let mut tasks_guard = self.tasks.write().await;
            let entry = tasks_guard
                .get_mut(task_id)
                .ok_or_else(|| format!("task '{task_id}' not found"))?;

            let mut old_q_pump = None;
            let mut new_q_pump = None;

            if let Some(cat_input) = category.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
            {
                let rule = categories
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(&cat_input) || c.id.eq_ignore_ascii_case(&cat_input));
                let cat_name = rule.map(|r| r.name.clone()).unwrap_or(cat_input);
                let target_dir = resolve_category_dir(&base_dir, rule, &cat_name);
                let _ = std::fs::create_dir_all(&target_dir);
                let old_path = PathBuf::from(&entry.status.output_path);
                let new_path = target_dir.join(&entry.status.filename);

                if old_path != new_path && !is_active_status(&entry.status.status) {
                    if entry.status.status.starts_with("completed") && old_path.exists() {
                        let mut dest = new_path;
                        let mut idx = 1u32;
                        while dest.exists() {
                            dest = adm_core::numbered_candidate(&target_dir.join(&entry.status.filename), idx);
                            idx += 1;
                        }
                        move_file_best_effort(&old_path, &dest)?;
                        if let Some(final_name) = dest.file_name().and_then(|n| n.to_str()) {
                            entry.status.filename = final_name.to_string();
                        }
                        entry.status.output_path = dest.display().to_string();
                    } else if entry.status.downloaded_bytes == 0 {
                        entry.status.output_path = new_path.display().to_string();
                    }
                }
                entry.status.category = cat_name;
            }

            if let Some(target_qid) = queue_id.filter(|q| !q.trim().is_empty()) {
                if entry.status.queue_id != target_qid {
                    let prev_qid = entry.status.queue_id.clone();
                    let was_active = is_active_status(&entry.status.status);
                    let next_order = self.store.next_queue_order(&target_qid).unwrap_or(1);
                    entry.status.queue_id = target_qid.clone();
                    entry.status.queue_order = next_order;
                    if was_active {
                        old_q_pump = Some(prev_qid);
                    }
                    if entry.status.status == "queued" {
                        new_q_pump = Some(target_qid);
                    }
                }
            }

            (
                old_q_pump,
                new_q_pump,
                entry.status.clone(),
                entry_to_stored_task(entry),
            )
        };

        if let Err(e) = self.store.upsert_task(&stored) {
            warn!(task_id, error = %e, "failed to persist moved task");
        }
        self.broadcast_task_progress(&dto);
        if let Some(qid) = old_queue_to_pump {
            self.pump_queue(&qid).await;
        }
        if let Some(qid) = new_queue_to_pump {
            self.pump_queue(&qid).await;
        }
        Ok(())
    }

    pub async fn redownload_task(&self, task_id: &str) -> bool {
        let reset_info = {
            let mut guard = self.tasks.write().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return false;
            };
            if let Some(ctrl) = entry.control.take() {
                ctrl.cancel();
            }
            if let Some(flag) = entry.media_cancel.take() {
                flag.store(true, Ordering::SeqCst);
            }
            for h in entry.abort_handles.drain(..) {
                h.abort();
            }
            entry.launch_id = 0;

            let out_path = PathBuf::from(&entry.status.output_path);
            let _ = std::fs::remove_file(adm_core::checkpoint_path_for(&out_path));
            let _ = std::fs::remove_file(adm_core::part_path_for(&out_path));
            let _ = std::fs::remove_dir_all(adm_media::default_media_work_dir(&out_path));

            entry.status.downloaded_bytes = 0;
            entry.status.total_splits = 0;
            entry.status.speed_bps = 0;
            entry.status.active_workers = 0;
            entry.status.segments.clear();
            entry.status.status = "paused".into();
            entry.conflict_policy = Some(ConflictPolicy::Overwrite);

            let stored = entry_to_stored_task(entry);
            Some(stored)
        };

        if let Some(stored) = reset_info {
            let _ = self.store.upsert_task(&stored);
            self.resume_task(task_id).await
        } else {
            false
        }
    }
}

pub(crate) fn entry_to_stored_task(entry: &TaskEntry) -> StoredTask {
    StoredTask {
        task_id: entry.status.task_id.clone(),
        url: entry.status.url.clone(),
        filename: entry.status.filename.clone(),
        output_path: entry.status.output_path.clone(),
        category: entry.status.category.clone(),
        queue_id: entry.status.queue_id.clone(),
        queue_order: entry.status.queue_order,
        task_kind: entry.status.task_kind.clone(),
        status: entry.status.status.clone(),
        downloaded_bytes: entry.status.downloaded_bytes,
        total_bytes: entry.status.total_bytes,
        total_splits: entry.status.total_splits,
        max_connections: entry.max_connections,
        speed_limit_bps: entry.speed_limit_bps,
        headers: entry.headers.clone(),
        method: entry.method.clone(),
        post_body_b64: entry.post_body_b64.clone(),
        referer: entry.status.referer.clone(),
        description: entry.status.description.clone(),
        expected_checksum: entry.status.expected_checksum.clone(),
        actual_checksum: entry.status.actual_checksum.clone(),
        checksum_status: entry.status.checksum_status.clone(),
        post_process_result: entry.status.post_process_result.clone(),
        media_selection_json: entry
            .media_selection
            .as_ref()
            .and_then(|s| serde_json::to_string(s).ok()),
        last_attempt_at: entry.status.last_attempt_at,
        retry_count: entry.status.retry_count,
        ignore_quota: entry.status.ignore_quota,
        force_sync_without_validator: entry.status.force_sync_without_validator,
        completion_action: entry.status.completion_action,
        is_live_recording: entry.status.is_live_recording,
        recorded_duration_secs: entry.status.recorded_duration_secs,
        server_last_modified: entry.server_last_modified.clone(),
        created_at: entry.created_at,
        updated_at: unix_now(),
    }
}

fn move_file_best_effort(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(from);
    Ok(())
}
