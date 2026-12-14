use adm_core::{load_checkpoint_for_part, save_checkpoint_atomic_for_part};
use adm_ipc::{Envelope, MessageBody};
use adm_store::unix_now;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tracing::{info, warn};

use crate::manager::task_ops::entry_to_stored_task;
use crate::manager::temp_paths::find_existing_part_and_checkpoint;
use crate::manager::DownloadManager;

#[derive(Debug, Clone)]
pub struct AddressRefreshSession {
    pub task_id: String,
    pub referer: Option<String>,
    pub filename: String,
    pub task_kind: String,
    pub started_at: i64,
}

pub struct RefreshCompletionInput {
    pub task_id: String,
    pub new_url: String,
    pub headers: HashMap<String, String>,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub method: Option<String>,
    pub post_body_b64: Option<String>,
}

impl DownloadManager {
    pub async fn begin_address_refresh(&self, task_id: &str) -> Result<(), String> {
        let (session, dto) = {
            let mut guard = self.tasks.write().await;
            let entry = guard
                .get_mut(task_id)
                .ok_or_else(|| format!("task '{task_id}' not found"))?;
            if entry.status.status.starts_with("completed") {
                return Err("cannot refresh address of a completed task".into());
            }

            let was_active = crate::manager::queue::is_active_status(&entry.status.status);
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
            if was_active {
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
            }
            entry.status.awaiting_address_refresh = true;

            let referer = entry.status.referer.clone().or_else(|| {
                entry
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                    .map(|(_, v)| v.clone())
            });
            let session = AddressRefreshSession {
                task_id: task_id.to_string(),
                referer,
                filename: entry.status.filename.clone(),
                task_kind: entry.status.task_kind.clone(),
                started_at: unix_now(),
            };
            (session, entry.status.clone())
        };

        // Clear any previously active refresh flag on a different task.
        if let Some(prev) = self.active_refresh.write().await.replace(session.clone()) {
            if prev.task_id != task_id {
                if let Some(entry) = self.tasks.write().await.get_mut(&prev.task_id) {
                    entry.status.awaiting_address_refresh = false;
                }
                let _ = self.events_tx.send(Envelope::request(
                    self.next_seq(),
                    MessageBody::AddressRefreshEnded {
                        task_id: prev.task_id,
                        completed: false,
                    },
                ));
            }
        }

        info!(task_id, referer = ?session.referer, "address refresh session started");
        self.broadcast_task_progress(&dto);
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::AddressRefreshStarted {
                task_id: session.task_id,
                referer: session.referer,
                filename: session.filename,
                task_kind: session.task_kind,
            },
        ));
        Ok(())
    }

    pub async fn cancel_address_refresh(&self, task_id: &str) -> bool {
        let mut active = self.active_refresh.write().await;
        let was_active = active
            .as_ref()
            .is_some_and(|s| s.task_id == task_id);
        if was_active {
            *active = None;
        }
        drop(active);

        let dto = {
            let mut guard = self.tasks.write().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return false;
            };
            if !entry.status.awaiting_address_refresh && !was_active {
                return false;
            }
            entry.status.awaiting_address_refresh = false;
            entry.status.clone()
        };

        self.broadcast_task_progress(&dto);
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::AddressRefreshEnded {
                task_id: task_id.to_string(),
                completed: false,
            },
        ));
        true
    }

    pub async fn active_refresh_target(&self) -> Option<(String, String)> {
        const REFRESH_TTL_SECS: i64 = 5 * 60;
        let now = unix_now();
        let active = self.active_refresh.read().await;
        active
            .as_ref()
            .filter(|s| now.saturating_sub(s.started_at) <= REFRESH_TTL_SECS)
            .map(|s| (s.task_id.clone(), s.task_kind.clone()))
    }

    pub async fn complete_address_refresh(
        &self,
        input: RefreshCompletionInput,
    ) -> Result<String, String> {
        let trimmed_url = input.new_url.trim().to_string();
        if trimmed_url.is_empty() {
            return Err("refreshed URL cannot be empty".into());
        }
        let normalized_method = input
            .method
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_uppercase());
        let validated_post_body = match input
            .post_body_b64
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(b64) => {
                if adm_core::auth::crypto::base64_decode(b64).is_none() {
                    return Err("invalid base64 in post_body_b64".into());
                }
                Some(b64.to_string())
            }
            None => None,
        };

        let temp_dir = self.temp_download_dir().await;
        let (dto, stored, output_path) = {
            let mut guard = self.tasks.write().await;
            let entry = guard
                .get_mut(&input.task_id)
                .ok_or_else(|| format!("task '{}' not found", input.task_id))?;

            entry.status.url = trimmed_url.clone();
            entry.status.awaiting_address_refresh = false;
            if let Some(m) = normalized_method {
                if m == "GET" && validated_post_body.is_none() {
                    entry.post_body_b64 = None;
                }
                entry.method = m;
            }
            if let Some(b64) = validated_post_body {
                entry.post_body_b64 = Some(b64);
                if entry.method.eq_ignore_ascii_case("GET") {
                    entry.method = "POST".into();
                }
            }
            for (k, v) in input.headers {
                entry.headers.insert(k, v);
            }
            if let Some(r) = input.referer.filter(|s| !s.trim().is_empty()) {
                entry.status.referer = Some(r.clone());
                entry.headers.insert("Referer".into(), r);
            }
            if let Some(c) = input.cookies.filter(|s| !s.trim().is_empty()) {
                entry.headers.insert("Cookie".into(), c);
            }
            if let Some(ua) = input.user_agent.filter(|s| !s.trim().is_empty()) {
                entry.headers.insert("User-Agent".into(), ua);
            }
            entry.status.headers = adm_ipc::filter_non_sensitive_headers(&entry.headers);

            let out_path = PathBuf::from(&entry.status.output_path);
            if entry.status.task_kind != "media" {
                relax_checkpoint_validators_for_refresh(
                    &out_path,
                    &trimmed_url,
                    temp_dir.as_deref(),
                );
            }
            (
                entry.status.clone(),
                entry_to_stored_task(entry),
                out_path,
            )
        };

        {
            let mut active = self.active_refresh.write().await;
            if active.as_ref().is_some_and(|s| s.task_id == input.task_id) {
                *active = None;
            }
        }

        if let Err(e) = self.store.upsert_task(&stored) {
            warn!(task_id = %input.task_id, error = %e, "failed to persist refreshed task URL");
        }
        info!(task_id = %input.task_id, path = %output_path.display(), "address refresh applied, resuming task");
        self.broadcast_task_progress(&dto);
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::AddressRefreshEnded {
                task_id: input.task_id.clone(),
                completed: true,
            },
        ));

        self.resume_task(&input.task_id).await;
        Ok(input.task_id)
    }
}

/// Preserve all downloaded segments and `total_size` in the `.adm.json` checkpoint while clearing
/// stale URL / ETag / Last-Modified validators so refreshed CDN signed mirrors resume seamlessly.
pub(crate) fn relax_checkpoint_validators_for_refresh(
    output_path: &Path,
    new_url: &str,
    temp_dir: Option<&Path>,
) {
    let (part_path, _) = find_existing_part_and_checkpoint(output_path, temp_dir);
    if let Ok(Some(mut cp)) = load_checkpoint_for_part(&part_path) {
        cp.url = new_url.to_string();
        cp.final_url = new_url.to_string();
        cp.etag = None;
        cp.last_modified = None;
        let _ = save_checkpoint_atomic_for_part(&part_path, &cp);
    }
}
