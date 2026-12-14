use adm_core::{
    apply_file_mtime_from_http_date, finalize_part_file, precheck_disk_conflict_in_temp,
    PrecheckDecision,
};
use adm_ipc::{
    ConflictPolicy, Envelope, MessageBody, OfferAction, TaskCompletionAction, TaskStatusDto,
    MAIN_QUEUE_ID,
};
use adm_media::RemuxBackend;
use adm_store::unix_now;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};

pub(crate) fn to_header_map(headers: &HashMap<String, String>) -> reqwest::header::HeaderMap {
    headers
        .iter()
        .filter_map(|(k, v)| {
            Some((
                reqwest::header::HeaderName::from_bytes(k.as_bytes()).ok()?,
                reqwest::header::HeaderValue::from_str(v).ok()?,
            ))
        })
        .collect()
}

pub(crate) fn take_internal_save_dir_header(
    headers: &mut HashMap<String, String>,
) -> Option<PathBuf> {
    let key = headers
        .keys()
        .find(|k| k.eq_ignore_ascii_case("x-adm-save-dir"))?
        .clone();
    headers
        .remove(&key)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}
use std::sync::Arc;
use uuid::Uuid;

use crate::manager::offers::PendingOffer;
use crate::manager::post_process::CompletedTaskHook;
use crate::manager::prefetch::{spawn_offer_prefetch, PrefetchHandle, PrefetchHandoff, PrefetchResult};
use crate::manager::relocate::move_file_best_effort;
use crate::manager::task_ops::entry_to_stored_task;
use crate::manager::workers::to_core_conflict_policy;
use crate::manager::{DownloadManager, TaskEntry};

pub(crate) enum OfferPrefetchResolution {
    FinalizedTask(String),
    Handoff {
        handoff: PrefetchHandoff,
        total_size: u64,
    },
    None,
}

pub(crate) struct StartNowPrefetchCtx {
    pub url: String,
    pub filename: String,
    pub headers: HashMap<String, String>,
    pub method: String,
    pub post_body_b64: Option<String>,
    pub proxy_override: Option<String>,
    pub category_override: Option<String>,
    pub save_dir_override: Option<PathBuf>,
    pub queue_id: Option<String>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub description: Option<String>,
    pub expected_checksum: Option<String>,
}

pub(crate) struct FinalizePrefetchedInput {
    pub url: String,
    pub filename: String,
    pub headers: HashMap<String, String>,
    pub method: String,
    pub post_body_b64: Option<String>,
    pub proxy_override: Option<String>,
    pub category_override: Option<String>,
    pub save_dir_override: Option<PathBuf>,
    pub queue_id: Option<String>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub description: Option<String>,
    pub expected_checksum: Option<String>,
    pub prefetch: PrefetchResult,
}

impl DownloadManager {
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn maybe_spawn_offer_prefetch(
        &self,
        enabled: bool,
        offer_id: String,
        offer_client: Option<reqwest::Client>,
        url: String,
        headers: reqwest::header::HeaderMap,
        auth: Option<adm_core::HttpAuth>,
        probe_info: Option<adm_core::ProbeInfo>,
        probed_stream: Option<reqwest::Response>,
        settings_max_mb: u64,
    ) -> Option<PrefetchHandle> {
        if !enabled {
            drop(probed_stream);
            return None;
        }
        let max_bytes = self.effective_offer_prefetch_max_bytes(settings_max_mb);
        let buffer_dir = self.prefetch_buffer_dir().await;
        let client = match offer_client {
            Some(c) => c,
            None => self.current_engine().await.client().clone(),
        };
        Some(spawn_offer_prefetch(
            offer_id,
            client,
            url,
            headers,
            auth,
            probe_info,
            probed_stream,
            buffer_dir,
            max_bytes,
        ))
    }

    pub async fn expire_stale_offers(&self) {
        let ttl = self.effective_offer_ttl_secs();
        let now = self.clock.read().unwrap().unix_secs();
        let expired: Vec<PendingOffer> = {
            let mut guard = self.pending_offers.write().await;
            let ids: Vec<String> = guard
                .iter()
                .filter(|(_, p)| now.saturating_sub(p.dto.created_at) >= ttl)
                .map(|(id, _)| id.clone())
                .collect();
            ids.into_iter()
                .filter_map(|id| guard.remove(&id))
                .collect()
        };
        for pending in expired {
            if let Some(handle) = pending.prefetch {
                handle.abort_and_cleanup().await;
            }
            let _ = self.events_tx.send(Envelope::request(
                self.next_seq(),
                MessageBody::DownloadOfferResolved {
                    offer_id: pending.dto.offer_id,
                    browser_download_id: pending.dto.browser_download_id,
                    accepted: false,
                    action: OfferAction::Reject,
                    task_id: None,
                    reason: Some("offer expired".into()),
                },
            ));
        }
    }

    pub(crate) async fn resolve_offer_prefetch_on_start(
        &self,
        handle: PrefetchHandle,
        ctx: StartNowPrefetchCtx,
    ) -> OfferPrefetchResolution {
        let res = handle.stop_and_take_result().await;
        if res.state.status == "completed" && res.buffer_path.is_file() {
            match self
                .finalize_prefetched_offer_download(FinalizePrefetchedInput {
                    url: ctx.url,
                    filename: ctx.filename,
                    headers: ctx.headers,
                    method: ctx.method,
                    post_body_b64: ctx.post_body_b64,
                    proxy_override: ctx.proxy_override,
                    category_override: ctx.category_override,
                    save_dir_override: ctx.save_dir_override,
                    queue_id: ctx.queue_id,
                    conflict_policy: ctx.conflict_policy,
                    description: ctx.description,
                    expected_checksum: ctx.expected_checksum,
                    prefetch: res,
                })
                .await
            {
                Ok(task_id) => return OfferPrefetchResolution::FinalizedTask(task_id),
                Err(failed_res) => {
                    let _ = std::fs::remove_file(&failed_res.buffer_path);
                    return OfferPrefetchResolution::None;
                }
            }
        }
        if res.state.bytes_written > 0
            && res.state.supports_range
            && res
                .state
                .total_size
                .is_some_and(|t| t > res.state.bytes_written)
            && res.buffer_path.is_file()
        {
            let total_size = res.state.total_size.unwrap();
            return OfferPrefetchResolution::Handoff {
                total_size,
                handoff: PrefetchHandoff {
                    buffer_path: res.buffer_path,
                    buffered_bytes: res.state.bytes_written,
                    total_size,
                    final_url: res.state.final_url,
                    etag: res.state.etag,
                    last_modified: res.state.last_modified,
                },
            };
        }
        let _ = std::fs::remove_file(&res.buffer_path);
        OfferPrefetchResolution::None
    }

    /// Atomically finalize a completely prefetched offer buffer to its target path with ZERO extra HTTP requests.
    pub(crate) async fn finalize_prefetched_offer_download(
        &self,
        input: FinalizePrefetchedInput,
    ) -> Result<String, PrefetchResult> {
        let FinalizePrefetchedInput {
            url,
            filename,
            headers,
            method,
            post_body_b64,
            proxy_override,
            category_override,
            save_dir_override,
            queue_id,
            conflict_policy,
            description,
            expected_checksum,
            prefetch,
        } = input;

        let disk_len = match std::fs::metadata(&prefetch.buffer_path) {
            Ok(m) if m.is_file() && m.len() == prefetch.state.bytes_written => m.len(),
            _ => return Err(prefetch),
        };
        let mut filename = crate::manager::offers::sanitize_task_filename(&filename);
        let mut headers = headers;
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
        let settings = self.settings().await;
        let effective_policy = conflict_policy.unwrap_or(settings.conflict_policy);
        let core_policy = to_core_conflict_policy(effective_policy);
        let temp_dir = crate::manager::temp_paths::configured_temp_dir(&settings.temp_download_dir);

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
        let output_path = dir.join(&filename);
        let precheck = match precheck_disk_conflict_in_temp(
            &output_path,
            temp_dir.as_deref(),
            core_policy,
            false,
        ) {
            Ok(d) => d,
            Err(_) => return Err(prefetch),
        };

        let (final_status, final_path, final_bytes) = match precheck {
            PrecheckDecision::Skip { target_path } => {
                let _ = std::fs::remove_file(&prefetch.buffer_path);
                ("skipped".to_string(), target_path, 0u64)
            }
            PrecheckDecision::AskConflict {
                target_path,
                part_path,
            } => {
                if let Some(parent) = part_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if move_file_best_effort(&prefetch.buffer_path, &part_path).is_err() {
                    return Err(prefetch);
                }
                ("conflict".to_string(), target_path, disk_len)
            }
            PrecheckDecision::Proceed { target_path } => {
                match finalize_part_file(&prefetch.buffer_path, &target_path, core_policy) {
                    Ok(out) => {
                        if !out.skipped && settings.set_file_mtime_from_server {
                            apply_file_mtime_from_http_date(
                                &out.final_path,
                                prefetch.state.last_modified.as_deref(),
                            );
                        }
                        if out.skipped {
                            ("skipped".to_string(), out.final_path, 0u64)
                        } else {
                            ("completed".to_string(), out.final_path, disk_len)
                        }
                    }
                    Err(_) => return Err(prefetch),
                }
            }
        };

        let final_filename = final_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&filename)
            .to_string();
        let resolved_qid = match queue_id.as_deref() {
            Some(sel) => self
                .resolve_queue_id(sel)
                .await
                .unwrap_or_else(|| MAIN_QUEUE_ID.to_string()),
            None => MAIN_QUEUE_ID.to_string(),
        };
        let now = unix_now();
        let queue_order = self.store.next_queue_order(&resolved_qid).unwrap_or(1);
        let referer_val = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
            .map(|(_, v)| v.clone());

        let dto = TaskStatusDto {
            task_id: task_id.clone(),
            url,
            filename: final_filename.clone(),
            output_path: final_path.display().to_string(),
            category: category.clone(),
            queue_id: resolved_qid.clone(),
            queue_order,
            task_kind: "file".into(),
            downloaded_bytes: final_bytes,
            total_bytes: Some(disk_len),
            speed_bps: 0,
            active_workers: 0,
            total_splits: 0,
            status: final_status.clone(),
            speed_limit_bps: None,
            completion_action: TaskCompletionAction::None,
            created_at: now,
            last_attempt_at: Some(now),
            retry_count: 0,
            ignore_quota: false,
            force_sync_without_validator: false,
            is_live_recording: false,
            recorded_duration_secs: 0,
            server_last_modified: prefetch.state.last_modified.clone(),
            referer: referer_val,
            description,
            expected_checksum: expected_checksum.clone(),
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
        let entry = TaskEntry {
            status: dto.clone(),
            headers,
            method,
            post_body_b64,
            proxy_override,
            max_connections: settings.default_max_connections.max(1),
            explicit_max_connections: None,
            speed_limit_bps: None,
            conflict_policy,
            explicit_filename: true,
            remux_backend: RemuxBackend::Auto,
            media_selection: None,
            subtitle_attachments: None,
            open_publish_draft_on_complete: false,
            server_last_modified: prefetch.state.last_modified,
            server_etag: prefetch.state.etag,
            next_retry_at: None,
            created_at: now,
            launch_id: 0,
            quota_exempt: Arc::new(AtomicBool::new(false)),
            live_bytes: Arc::new(AtomicU64::new(final_bytes)),
            control: None,
            media_cancel: None,
            abort_handles: vec![],
        };
        let stored = entry_to_stored_task(&entry);
        let _ = self.store.upsert_task(&stored);
        self.tasks.write().await.insert(task_id.clone(), entry);
        self.broadcast_task_progress(&dto);

        if final_status == "completed" {
            let _ = self.record_quota_bytes_and_check(disk_len);
            let hook = CompletedTaskHook {
                task_id: task_id.clone(),
                filename: final_filename,
                category,
                output_path: final_path,
                completion_action: TaskCompletionAction::None,
                expected_checksum,
            };
            self.check_queue_completion_action(&resolved_qid).await;
            let hook_mgr = self.clone();
            tokio::spawn(async move {
                hook_mgr.handle_task_completed_hooks(hook).await;
            });
        }
        Ok(task_id)
    }
}
