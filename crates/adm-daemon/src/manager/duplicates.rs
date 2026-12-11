use adm_ipc::{
    normalize_url_for_dedup, ConflictPolicy, DuplicateUrlAction, DuplicateUrlPolicy, Envelope,
    MessageBody, OfferAction, TaskCompletionAction,
};
use adm_store::unix_now;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use super::queue::is_active_status;
use super::spawn::FileDownloadParams;
use super::temp_paths::has_existing_part_artifact;
use super::title::is_media_manifest_url;
use super::{infer_name_from_url, DownloadManager};

const PENDING_DUPLICATE_TTL_SECS: i64 = 10 * 60;

pub struct PendingDuplicate {
    pub pending_id: String,
    pub existing_task_id: String,
    pub suggested_filename: String,
    pub from_offer: bool,
    pub browser_download_id: Option<i64>,
    pub params: FileDownloadParams,
    pub created_at: i64,
}

pub struct DirectDownloadInput {
    pub url: String,
    pub filename: Option<String>,
    pub headers: HashMap<String, String>,
    pub max_connections: Option<usize>,
    pub speed_limit_bps: Option<u64>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub method: Option<String>,
    pub post_body_b64: Option<String>,
    pub expected_checksum: Option<String>,
    pub proxy_override: Option<String>,
    pub save_dir: Option<String>,
    pub queue_id: Option<String>,
    pub start_now: Option<bool>,
    pub completion_action: Option<TaskCompletionAction>,
}

struct ExistingTaskMatch {
    task_id: String,
    filename: String,
    status: String,
    output_path: String,
}

impl DownloadManager {
    pub async fn handle_download_file(&self, input: DirectDownloadInput) -> MessageBody {
        let explicit_name = input
            .filename
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let has_explicit_filename = explicit_name.is_some();
        let fname = explicit_name.unwrap_or_else(|| infer_name_from_url(&input.url));
        let params = FileDownloadParams {
            url: input.url,
            filename: fname,
            has_explicit_filename,
            headers: input.headers,
            explicit_max_connections: input.max_connections,
            speed_limit_bps: input.speed_limit_bps.filter(|&r| r > 0),
            conflict_policy: input.conflict_policy,
            method: input.method,
            post_body_b64: input.post_body_b64,
            category_override: None,
            save_dir_override: input
                .save_dir
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
            queue_id: input
                .queue_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            start_paused: !input.start_now.unwrap_or(true),
            known_total_bytes: None,
            expected_checksum: input
                .expected_checksum
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            description: None,
            proxy_override: input
                .proxy_override
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            completion_action: input.completion_action,
            prefetch_handoff: None,
        };

        match self.check_duplicate_and_handle(params, false, None).await {
            Ok(decision) => decision,
            Err(params) => {
                let task_id = self.spawn_file_download_params(params).await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(task_id),
                    reason: None,
                    offer_id: None,
                    pending_confirmation: false,
                }
            }
        }
    }

    /// Check if `params.url` matches an existing task's normalized URL.
    /// Returns `Ok(MessageBody)` when duplicate handling intercepted the request, or `Err(params)`
    /// to continue normal creation/offer handling.
    pub(crate) async fn check_duplicate_and_handle(
        &self,
        params: FileDownloadParams,
        from_offer: bool,
        browser_download_id: Option<i64>,
    ) -> Result<MessageBody, FileDownloadParams> {
        let Some(existing) = self.find_existing_duplicate_task(&params.url).await else {
            return Err(params);
        };

        let settings = self.settings().await;
        let base_name = if params.has_explicit_filename {
            super::offers::sanitize_task_filename(&params.filename)
        } else {
            existing.filename.clone()
        };
        let task_kind = if is_media_manifest_url(&params.url) {
            "media"
        } else {
            "file"
        };
        let (_, target_dir) = self
            .resolve_category_and_dir(&params.url, &base_name, task_kind)
            .await;

        if settings.silent_download_mode || settings.duplicate_url_policy != DuplicateUrlPolicy::Ask
        {
            let policy = match settings.duplicate_url_policy {
                DuplicateUrlPolicy::Ask => DuplicateUrlPolicy::AutoRename,
                other => other,
            };
            let decision = self
                .apply_auto_duplicate_policy(policy, existing, params, &target_dir, &base_name)
                .await;
            return Ok(decision);
        }

        let suggested_filename = self
            .suggest_unique_duplicate_filename(&target_dir, &base_name)
            .await;
        let pending_id = Uuid::new_v4().to_string();
        let now = unix_now();
        let url_for_event = params.url.clone();

        {
            let mut guard = self.pending_duplicates.write().await;
            guard.retain(|_, p| now.saturating_sub(p.created_at) <= PENDING_DUPLICATE_TTL_SECS);
            guard.insert(
                pending_id.clone(),
                PendingDuplicate {
                    pending_id: pending_id.clone(),
                    existing_task_id: existing.task_id.clone(),
                    suggested_filename: suggested_filename.clone(),
                    from_offer,
                    browser_download_id,
                    params,
                    created_at: now,
                },
            );
        }

        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::DuplicateUrlDetected {
                pending_id: pending_id.clone(),
                url: url_for_event,
                existing_task_id: existing.task_id,
                existing_filename: existing.filename,
                existing_status: existing.status,
                existing_output_path: existing.output_path,
                suggested_filename,
                browser_download_id,
            },
        ));

        if from_offer && self.gui_client_count() == 0 {
            let _ = self.platform.launch_gui();
        }

        Ok(MessageBody::DownloadDecision {
            accepted: false,
            task_id: None,
            reason: Some("duplicate URL detected; awaiting user resolution".into()),
            offer_id: Some(pending_id),
            pending_confirmation: true,
        })
    }

    pub async fn resolve_duplicate_url(
        &self,
        pending_id: &str,
        action: DuplicateUrlAction,
    ) -> MessageBody {
        let now = unix_now();
        let pending = {
            let mut guard = self.pending_duplicates.write().await;
            guard.retain(|_, p| now.saturating_sub(p.created_at) <= PENDING_DUPLICATE_TTL_SECS);
            guard.remove(pending_id)
        };
        let Some(mut pending) = pending else {
            return MessageBody::Error {
                code: "duplicate_not_found".into(),
                message: format!("pending duplicate '{pending_id}' not found or expired"),
            };
        };

        let (resolved_task_id, offer_accepted) = match action {
            DuplicateUrlAction::OpenExisting => {
                self.open_or_resume_existing(&pending.existing_task_id)
                    .await;
                (Some(pending.existing_task_id), true)
            }
            DuplicateUrlAction::OverwriteExisting => {
                let tid = self
                    .overwrite_existing_duplicate(&pending.existing_task_id, pending.params)
                    .await;
                (Some(tid), true)
            }
            DuplicateUrlAction::DownloadAsNew => {
                let task_kind = if is_media_manifest_url(&pending.params.url) {
                    "media"
                } else {
                    "file"
                };
                let (_, dir) = self
                    .resolve_category_and_dir(
                        &pending.params.url,
                        &pending.suggested_filename,
                        task_kind,
                    )
                    .await;
                let unique = self
                    .suggest_unique_duplicate_filename(&dir, &pending.suggested_filename)
                    .await;
                pending.params.filename = unique;
                pending.params.has_explicit_filename = true;
                pending.params.conflict_policy = Some(ConflictPolicy::AutoRename);
                let new_tid = self.spawn_file_download_params(pending.params).await;
                (Some(new_tid), true)
            }
            DuplicateUrlAction::Cancel => (None, false),
        };

        let resolved_msg = MessageBody::DuplicateUrlResolved {
            pending_id: pending.pending_id.clone(),
            action,
            task_id: resolved_task_id.clone(),
        };
        let _ = self
            .events_tx
            .send(Envelope::request(self.next_seq(), resolved_msg.clone()));

        if pending.from_offer {
            let _ = self.events_tx.send(Envelope::request(
                self.next_seq(),
                MessageBody::DownloadOfferResolved {
                    offer_id: pending.pending_id,
                    browser_download_id: pending.browser_download_id,
                    accepted: offer_accepted,
                    action: if offer_accepted {
                        OfferAction::StartNow
                    } else {
                        OfferAction::Reject
                    },
                    task_id: resolved_task_id,
                    reason: (!offer_accepted).then(|| "duplicate URL cancelled".into()),
                },
            ));
        }

        resolved_msg
    }

    async fn apply_auto_duplicate_policy(
        &self,
        policy: DuplicateUrlPolicy,
        existing: ExistingTaskMatch,
        mut params: FileDownloadParams,
        target_dir: &Path,
        base_name: &str,
    ) -> MessageBody {
        match policy {
            DuplicateUrlPolicy::OpenExisting => {
                self.open_or_resume_existing(&existing.task_id).await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(existing.task_id),
                    reason: Some("opened existing duplicate task".into()),
                    offer_id: None,
                    pending_confirmation: false,
                }
            }
            DuplicateUrlPolicy::Overwrite => {
                let tid = self
                    .overwrite_existing_duplicate(&existing.task_id, params)
                    .await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(tid),
                    reason: Some("overwriting existing duplicate task".into()),
                    offer_id: None,
                    pending_confirmation: false,
                }
            }
            DuplicateUrlPolicy::AutoRename | DuplicateUrlPolicy::Ask => {
                let unique = self
                    .suggest_unique_duplicate_filename(target_dir, base_name)
                    .await;
                params.filename = unique;
                params.has_explicit_filename = true;
                params.conflict_policy = Some(ConflictPolicy::AutoRename);
                let tid = self.spawn_file_download_params(params).await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(tid),
                    reason: Some("duplicate auto-renamed as new task".into()),
                    offer_id: None,
                    pending_confirmation: false,
                }
            }
            DuplicateUrlPolicy::Skip => MessageBody::DownloadDecision {
                accepted: false,
                task_id: None,
                reason: Some("duplicate URL skipped".into()),
                offer_id: None,
                pending_confirmation: false,
            },
        }
    }

    async fn open_or_resume_existing(&self, task_id: &str) {
        let info = {
            let guard = self.tasks.read().await;
            guard
                .get(task_id)
                .map(|e| (e.status.status.clone(), PathBuf::from(&e.status.output_path)))
        };
        let Some((status, output_path)) = info else {
            return;
        };
        if status.starts_with("completed") || status == "skipped" {
            let _ = self.platform.open_file(&output_path);
        } else if !is_active_status(&status) && status != "queued" {
            let _ = self.resume_task(task_id).await;
        }
    }

    async fn overwrite_existing_duplicate(
        &self,
        existing_task_id: &str,
        mut fallback_params: FileDownloadParams,
    ) -> String {
        if !fallback_params.headers.is_empty() || fallback_params.proxy_override.is_some() {
            if let Some(entry) = self.tasks.write().await.get_mut(existing_task_id) {
                for (k, v) in &fallback_params.headers {
                    entry.headers.insert(k.clone(), v.clone());
                }
                entry.status.headers = adm_ipc::filter_non_sensitive_headers(&entry.headers);
                if fallback_params.proxy_override.is_some() {
                    entry.proxy_override = fallback_params.proxy_override.clone();
                }
            }
        }
        if self.redownload_task(existing_task_id).await {
            existing_task_id.to_string()
        } else {
            fallback_params.conflict_policy = Some(ConflictPolicy::Overwrite);
            self.spawn_file_download_params(fallback_params).await
        }
    }

    async fn find_existing_duplicate_task(&self, url: &str) -> Option<ExistingTaskMatch> {
        let needle = normalize_url_for_dedup(url);
        let guard = self.tasks.read().await;
        guard
            .values()
            .filter(|e| normalize_url_for_dedup(&e.status.url) == needle)
            .max_by_key(|e| e.created_at)
            .map(|e| ExistingTaskMatch {
                task_id: e.status.task_id.clone(),
                filename: e.status.filename.clone(),
                status: e.status.status.clone(),
                output_path: e.status.output_path.clone(),
            })
    }

    async fn suggest_unique_duplicate_filename(&self, dir: &Path, base_name: &str) -> String {
        let clean = super::offers::sanitize_task_filename(base_name);
        let base_path = dir.join(&clean);
        let temp_dir = self.temp_download_dir().await;
        let tasks_guard = self.tasks.read().await;
        let is_taken = |p: &Path| {
            let s = p.display().to_string();
            p.exists()
                || has_existing_part_artifact(p, temp_dir.as_deref())
                || tasks_guard.values().any(|e| e.status.output_path == s)
        };
        if !is_taken(&base_path) {
            return clean;
        }
        for idx in 1..=10_000u32 {
            let candidate = adm_core::numbered_candidate(&base_path, idx);
            if !is_taken(&candidate) {
                return candidate
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&clean)
                    .to_string();
            }
        }
        clean
    }
}
