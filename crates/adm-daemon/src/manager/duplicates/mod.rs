mod payload;

pub use payload::{DirectDownloadInput, PendingDuplicate, PendingDuplicatePayload};

use adm_ipc::{
    normalize_url_for_dedup, ConflictPolicy, DuplicateUrlAction, DuplicateUrlPolicy, Envelope,
    MessageBody, OfferAction,
};
use adm_store::unix_now;
use payload::ExistingTaskMatch;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use super::queue::is_active_status;
use super::spawn::FileDownloadParams;
use super::spawn_media::MediaDownloadParams;
use super::temp_paths::has_existing_part_artifact;
use super::{infer_name_from_url, DownloadManager};

const PENDING_DUPLICATE_TTL_SECS: i64 = 10 * 60;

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
            subtitle_attachments: None,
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
    pub(crate) async fn check_duplicate_and_handle(
        &self,
        params: FileDownloadParams,
        from_offer: bool,
        browser_download_id: Option<i64>,
    ) -> Result<MessageBody, FileDownloadParams> {
        match self
            .check_duplicate_payload_and_handle(
                PendingDuplicatePayload::File(params),
                from_offer,
                browser_download_id,
            )
            .await
        {
            Ok(decision) => Ok(decision),
            Err(PendingDuplicatePayload::File(params)) => Err(params),
            Err(PendingDuplicatePayload::Media(_)) => unreachable!(),
        }
    }

    /// Check if `params.manifest_url` matches an existing task's normalized URL, enforcing the same
    /// `settings.duplicate_url_policy` handling as direct file downloads.
    pub(crate) async fn check_duplicate_media_and_handle(
        &self,
        params: MediaDownloadParams,
    ) -> Result<MessageBody, MediaDownloadParams> {
        match self
            .check_duplicate_payload_and_handle(PendingDuplicatePayload::Media(params), false, None)
            .await
        {
            Ok(decision) => Ok(decision),
            Err(PendingDuplicatePayload::Media(params)) => Err(params),
            Err(PendingDuplicatePayload::File(_)) => unreachable!(),
        }
    }

    async fn check_duplicate_payload_and_handle(
        &self,
        payload: PendingDuplicatePayload,
        from_offer: bool,
        browser_download_id: Option<i64>,
    ) -> Result<MessageBody, PendingDuplicatePayload> {
        let Some(existing) = self.find_existing_duplicate_task(payload.url()).await else {
            return Err(payload);
        };

        let settings = self.settings().await;
        let base_name = match &payload {
            PendingDuplicatePayload::File(p) if p.has_explicit_filename => {
                super::offers::sanitize_task_filename(&p.filename)
            }
            PendingDuplicatePayload::Media(p) if !p.filename.trim().is_empty() => {
                super::offers::sanitize_task_filename(
                    &self
                        .resolve_media_filename(&p.manifest_url, &p.filename, &p.headers)
                        .await,
                )
            }
            _ => existing.filename.clone(),
        };
        let (cat_ov, dir_ov) = payload.dir_overrides();
        let (_, target_dir) = self
            .resolve_category_and_dir_with_overrides(
                payload.url(),
                &base_name,
                payload.task_kind(),
                cat_ov,
                dir_ov,
            )
            .await;

        if settings.silent_download_mode || settings.duplicate_url_policy != DuplicateUrlPolicy::Ask
        {
            let policy = match settings.duplicate_url_policy {
                DuplicateUrlPolicy::Ask => DuplicateUrlPolicy::AutoRename,
                other => other,
            };
            return Ok(self
                .apply_auto_duplicate_policy(policy, existing, payload, &target_dir, &base_name)
                .await);
        }

        let suggested_filename = self
            .suggest_unique_duplicate_filename(&target_dir, &base_name)
            .await;
        let pending_id = Uuid::new_v4().to_string();
        let now = unix_now();
        let url_for_event = payload.url().to_string();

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
                    payload,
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
        let Some(pending) = pending else {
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
                    .overwrite_existing_duplicate(&pending.existing_task_id, pending.payload)
                    .await;
                (Some(tid), true)
            }
            DuplicateUrlAction::DownloadAsNew => {
                let new_tid = self
                    .spawn_duplicate_as_new(pending.payload, &pending.suggested_filename)
                    .await;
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

    async fn spawn_duplicate_as_new(
        &self,
        payload: PendingDuplicatePayload,
        base_name: &str,
    ) -> String {
        let (cat_ov, dir_ov) = payload.dir_overrides();
        let (_, dir) = self
            .resolve_category_and_dir_with_overrides(
                payload.url(),
                base_name,
                payload.task_kind(),
                cat_ov,
                dir_ov,
            )
            .await;
        let unique = self
            .suggest_unique_duplicate_filename(&dir, base_name)
            .await;
        self.spawn_renamed_payload(payload, unique).await
    }

    async fn spawn_renamed_payload(
        &self,
        payload: PendingDuplicatePayload,
        unique: String,
    ) -> String {
        match payload {
            PendingDuplicatePayload::File(mut params) => {
                params.filename = unique;
                params.has_explicit_filename = true;
                params.conflict_policy = Some(ConflictPolicy::AutoRename);
                self.spawn_file_download_params(params).await
            }
            PendingDuplicatePayload::Media(mut params) => {
                params.filename = unique;
                self.spawn_media_download_params(params).await
            }
        }
    }

    async fn apply_auto_duplicate_policy(
        &self,
        policy: DuplicateUrlPolicy,
        existing: ExistingTaskMatch,
        payload: PendingDuplicatePayload,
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
                    .overwrite_existing_duplicate(&existing.task_id, payload)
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
                let tid = self.spawn_renamed_payload(payload, unique).await;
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
        fallback_payload: PendingDuplicatePayload,
    ) -> String {
        if !fallback_payload.headers().is_empty()
            || fallback_payload.proxy_override().is_some()
            || matches!(fallback_payload, PendingDuplicatePayload::Media(_))
        {
            if let Some(entry) = self.tasks.write().await.get_mut(existing_task_id) {
                for (k, v) in fallback_payload.headers() {
                    entry.headers.insert(k.clone(), v.clone());
                }
                entry.status.headers = adm_ipc::filter_non_sensitive_headers(&entry.headers);
                if let Some(proxy) = fallback_payload.proxy_override() {
                    entry.proxy_override = Some(proxy.clone());
                }
                if let PendingDuplicatePayload::Media(ref m) = fallback_payload {
                    entry.remux_backend = m.backend;
                    if m.selection.is_some() {
                        entry.media_selection = m.selection.clone();
                    }
                }
            }
        }
        if self.redownload_task(existing_task_id).await {
            existing_task_id.to_string()
        } else {
            match fallback_payload {
                PendingDuplicatePayload::File(mut params) => {
                    params.conflict_policy = Some(ConflictPolicy::Overwrite);
                    self.spawn_file_download_params(params).await
                }
                PendingDuplicatePayload::Media(params) => {
                    self.spawn_media_download_params(params).await
                }
            }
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
