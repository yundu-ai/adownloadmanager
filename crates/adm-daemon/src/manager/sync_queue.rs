use adm_core::auth::{send_with_auth, HttpAuth};
use adm_core::probe_request;
use adm_ipc::{ConflictPolicy, Envelope, MessageBody, QueueType};
use adm_store::unix_now;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, CONTENT_LENGTH, ETAG, LAST_MODIFIED,
};
use reqwest::{Client, Method, StatusCode};
use std::collections::HashMap;
use std::path::PathBuf;
use tokio::time::Duration;
use tracing::{info, warn};

use super::queue::is_active_status;
use super::task_ops::entry_to_stored_task;
use super::DownloadManager;

const SYNC_SKIPPED_PREFIX: &str = "Sync skipped:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncProbeResult {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub content_length: Option<u64>,
}

impl SyncProbeResult {
    pub fn has_any_validator(&self) -> bool {
        self.etag.is_some() || self.last_modified.is_some() || self.content_length.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncDecision {
    Unchanged,
    SkippedNoValidator,
    Redownload {
        forced_without_validator: bool,
        reason: String,
    },
}

pub fn compare_sync_validators(
    remote: &SyncProbeResult,
    stored_etag: Option<&str>,
    stored_last_modified: Option<&str>,
    stored_total_bytes: Option<u64>,
    local_exists_and_completed: bool,
    force_sync_without_validator: bool,
) -> SyncDecision {
    if !remote.has_any_validator() {
        if force_sync_without_validator {
            return SyncDecision::Redownload {
                forced_without_validator: true,
                reason: "forced redownload (no remote validator headers)".into(),
            };
        }
        return SyncDecision::SkippedNoValidator;
    }

    if !local_exists_and_completed {
        return SyncDecision::Redownload {
            forced_without_validator: false,
            reason: "local file missing or incomplete".into(),
        };
    }

    let etag_changed = match (remote.etag.as_deref(), stored_etag) {
        (Some(r), Some(s)) => r != s,
        _ => false,
    };
    let lm_changed = match (remote.last_modified.as_deref(), stored_last_modified) {
        (Some(r), Some(s)) => r != s,
        _ => false,
    };
    let len_changed = match (remote.content_length, stored_total_bytes) {
        (Some(r), Some(s)) => r != s,
        _ => false,
    };

    if etag_changed {
        return SyncDecision::Redownload {
            forced_without_validator: false,
            reason: "remote ETag changed".into(),
        };
    }
    if lm_changed {
        return SyncDecision::Redownload {
            forced_without_validator: false,
            reason: "remote Last-Modified changed".into(),
        };
    }
    if len_changed {
        return SyncDecision::Redownload {
            forced_without_validator: false,
            reason: "remote Content-Length changed".into(),
        };
    }

    let had_any_stored =
        stored_etag.is_some() || stored_last_modified.is_some() || stored_total_bytes.is_some();
    if !had_any_stored {
        return SyncDecision::Redownload {
            forced_without_validator: false,
            reason: "no baseline validator stored locally".into(),
        };
    }

    SyncDecision::Unchanged
}

fn header_str(headers: &HeaderMap, name: &HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn build_probe_headers(raw: &HashMap<String, String>) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in raw {
        if k.eq_ignore_ascii_case("x-adm-skip-site-login") {
            continue;
        }
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            map.insert(name, val);
        }
    }
    map.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    map
}

/// Issue a lightweight `HEAD` probe (falling back to `GET Range: bytes=0-0` if the server
/// rejects `HEAD` with 400/403/405/501) and return remote validators without downloading the body.
pub async fn probe_remote_validators(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    auth: Option<&HttpAuth>,
) -> Result<SyncProbeResult, String> {
    let header_map = build_probe_headers(headers);
    let timeout = Some(Duration::from_secs(20));

    let resp = send_with_auth(client, &Method::HEAD, url, &header_map, None, auth, timeout)
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    if status.is_success() {
        let h = resp.headers();
        let etag = header_str(h, &ETAG);
        let last_modified = header_str(h, &LAST_MODIFIED);
        let content_length = header_str(h, &CONTENT_LENGTH).and_then(|s| s.parse::<u64>().ok());
        return Ok(SyncProbeResult {
            etag,
            last_modified,
            content_length,
        });
    }

    if matches!(
        status,
        StatusCode::METHOD_NOT_ALLOWED
            | StatusCode::NOT_IMPLEMENTED
            | StatusCode::BAD_REQUEST
            | StatusCode::FORBIDDEN
    ) {
        drop(resp);
        let outcome =
            probe_request(client, url, &Method::GET, None, &header_map, auth, timeout)
                .await
                .map_err(|e| e.to_string())?;
        return Ok(SyncProbeResult {
            etag: outcome.info.etag,
            last_modified: outcome.info.last_modified,
            content_length: outcome.info.total_size,
        });
    }

    Err(format!("sync probe HTTP status {}", status.as_u16()))
}

struct SyncCandidate {
    task_id: String,
    url: String,
    output_path: PathBuf,
    headers: HashMap<String, String>,
    proxy_override: Option<String>,
    stored_etag: Option<String>,
    stored_last_modified: Option<String>,
    stored_total_bytes: Option<u64>,
    completed: bool,
    force_sync_without_validator: bool,
}

impl DownloadManager {
    fn emit_sync_event(&self, queue_id: &str, task_id: &str, outcome: &str, message: String) {
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::SyncQueueEvent {
                queue_id: queue_id.to_string(),
                task_id: task_id.to_string(),
                outcome: outcome.to_string(),
                message,
            },
        ));
    }

    /// Execute one unidirectional sync probe pass over every non-active task in a `Sync` Queue.
    /// Returns the number of tasks queued for silent-overwrite redownload.
    pub async fn sync_queue_now(&self, queue_id: &str) -> Result<usize, String> {
        {
            let guard = self.queues.read().await;
            let q = guard
                .get(queue_id)
                .ok_or_else(|| format!("unknown queue_id: {queue_id}"))?;
            if q.queue_type != QueueType::Sync {
                return Err(format!("queue '{}' is not a Sync Queue", q.name));
            }
        }

        let now_min = self.clock.read().unwrap().now().minute_epoch;
        self.sync_last_run
            .lock()
            .unwrap()
            .insert(queue_id.to_string(), now_min);

        let candidates: Vec<SyncCandidate> = {
            let tasks = self.tasks.read().await;
            let mut list: Vec<(i64, i64, SyncCandidate)> = tasks
                .values()
                .filter(|e| {
                    e.status.queue_id == queue_id && !is_active_status(&e.status.status)
                })
                .map(|e| {
                    (
                        e.status.queue_order,
                        e.created_at,
                        SyncCandidate {
                            task_id: e.status.task_id.clone(),
                            url: e.status.url.clone(),
                            output_path: PathBuf::from(&e.status.output_path),
                            headers: e.headers.clone(),
                            proxy_override: e.proxy_override.clone(),
                            stored_etag: e.server_etag.clone(),
                            stored_last_modified: e.server_last_modified.clone(),
                            stored_total_bytes: e.status.total_bytes,
                            completed: e.status.status.starts_with("completed"),
                            force_sync_without_validator: e.status.force_sync_without_validator,
                        },
                    )
                })
                .collect();
            list.sort_by_key(|(order, created, _)| (*order, *created));
            list.into_iter().map(|(_, _, c)| c).collect()
        };

        let client = self.current_engine().await.client().clone();
        let settings = self.settings().await;
        let mut redownload_count = 0usize;

        for cand in candidates {
            let skip_auth = cand
                .headers
                .keys()
                .any(|k| k.eq_ignore_ascii_case("x-adm-skip-site-login"));
            let auth = if skip_auth {
                None
            } else {
                self.resolve_site_auth(&cand.url).await
            };
            let probe_client = match cand.proxy_override.as_deref().and_then(|ov| {
                super::routing::build_client_with_proxy_override(
                    ov,
                    &settings.proxy_bypass_list,
                    &settings.default_user_agent,
                )
            }) {
                Some(c) => c,
                None => client.clone(),
            };
            let now_unix = unix_now();

            match probe_remote_validators(&probe_client, &cand.url, &cand.headers, auth.as_ref())
                .await
            {
                Ok(remote) => {
                    let local_ok = cand.completed && cand.output_path.exists();
                    let decision = compare_sync_validators(
                        &remote,
                        cand.stored_etag.as_deref(),
                        cand.stored_last_modified.as_deref(),
                        cand.stored_total_bytes,
                        local_ok,
                        cand.force_sync_without_validator,
                    );
                    match decision {
                        SyncDecision::SkippedNoValidator => {
                            let note = format!(
                                "{SYNC_SKIPPED_PREFIX} remote server returned no validator headers (ETag/Last-Modified/Content-Length); enable force_sync_without_validator to force redownload"
                            );
                            self.apply_sync_skip(&cand.task_id, now_unix, &note).await;
                            self.emit_sync_event(
                                queue_id,
                                &cand.task_id,
                                "skipped_no_validator",
                                note,
                            );
                        }
                        SyncDecision::Unchanged => {
                            self.apply_sync_unchanged(&cand.task_id, now_unix, &remote)
                                .await;
                            self.emit_sync_event(
                                queue_id,
                                &cand.task_id,
                                "unchanged",
                                "remote resource unchanged".into(),
                            );
                        }
                        SyncDecision::Redownload {
                            forced_without_validator,
                            reason,
                        } => {
                            info!(
                                queue_id,
                                task_id = %cand.task_id,
                                forced_without_validator,
                                %reason,
                                "Sync Queue queuing silent-overwrite redownload"
                            );
                            self.prepare_sync_redownload(&cand.task_id, now_unix).await;
                            let outcome = if forced_without_validator {
                                "forced_no_validator"
                            } else {
                                "updated"
                            };
                            self.emit_sync_event(queue_id, &cand.task_id, outcome, reason);
                            redownload_count += 1;
                        }
                    }
                }
                Err(err) => {
                    warn!(queue_id, task_id = %cand.task_id, error = %err, "Sync Queue probe failed");
                    self.touch_last_attempt(&cand.task_id, now_unix).await;
                    self.emit_sync_event(queue_id, &cand.task_id, "error", err);
                }
            }
        }

        if redownload_count > 0 {
            self.pump_queue_inner(queue_id, true).await;
        }
        Ok(redownload_count)
    }

    async fn apply_sync_skip(&self, task_id: &str, now_unix: i64, note: &str) {
        let updated = {
            let mut tasks = self.tasks.write().await;
            tasks.get_mut(task_id).map(|entry| {
                entry.status.last_attempt_at = Some(now_unix);
                let replace_desc = entry
                    .status
                    .description
                    .as_deref()
                    .is_none_or(|d| d.trim().is_empty() || d.starts_with(SYNC_SKIPPED_PREFIX));
                if replace_desc {
                    entry.status.description = Some(note.to_string());
                }
                (entry.status.clone(), entry_to_stored_task(entry))
            })
        };
        if let Some((dto, stored)) = updated {
            let _ = self.store.upsert_task(&stored);
            self.broadcast_task_progress(&dto);
        }
    }

    async fn apply_sync_unchanged(
        &self,
        task_id: &str,
        now_unix: i64,
        remote: &SyncProbeResult,
    ) {
        let updated = {
            let mut tasks = self.tasks.write().await;
            tasks.get_mut(task_id).map(|entry| {
                entry.status.last_attempt_at = Some(now_unix);
                if entry.server_etag.is_none() && remote.etag.is_some() {
                    entry.server_etag = remote.etag.clone();
                }
                if entry.server_last_modified.is_none() && remote.last_modified.is_some() {
                    entry.server_last_modified = remote.last_modified.clone();
                }
                if entry.status.total_bytes.is_none() && remote.content_length.is_some() {
                    entry.status.total_bytes = remote.content_length;
                }
                (entry.status.clone(), entry_to_stored_task(entry))
            })
        };
        if let Some((dto, stored)) = updated {
            let _ = self.store.upsert_task(&stored);
            self.broadcast_task_progress(&dto);
        }
    }

    async fn prepare_sync_redownload(&self, task_id: &str, now_unix: i64) {
        let temp_dir = self.temp_download_dir().await;
        let updated = {
            let mut tasks = self.tasks.write().await;
            tasks.get_mut(task_id).map(|entry| {
                let out_path = PathBuf::from(&entry.status.output_path);
                super::temp_paths::remove_task_temp_artifacts(&out_path, temp_dir.as_deref());

                entry.status.downloaded_bytes = 0;
                entry.status.total_splits = 0;
                entry.status.speed_bps = 0;
                entry.status.active_workers = 0;
                entry.status.segments.clear();
                entry.status.status = "queued".into();
                entry.status.last_attempt_at = Some(now_unix);
                entry.next_retry_at = None;
                entry.conflict_policy = Some(ConflictPolicy::Overwrite);
                if entry
                    .status
                    .description
                    .as_deref()
                    .is_some_and(|d| d.starts_with(SYNC_SKIPPED_PREFIX))
                {
                    entry.status.description = None;
                }
                (entry.status.clone(), entry_to_stored_task(entry))
            })
        };
        if let Some((dto, stored)) = updated {
            let _ = self.store.upsert_task(&stored);
            self.broadcast_task_progress(&dto);
        }
    }

    async fn touch_last_attempt(&self, task_id: &str, now_unix: i64) {
        let stored = {
            let mut tasks = self.tasks.write().await;
            tasks.get_mut(task_id).map(|entry| {
                entry.status.last_attempt_at = Some(now_unix);
                entry_to_stored_task(entry)
            })
        };
        if let Some(s) = stored {
            let _ = self.store.upsert_task(&s);
        }
    }

    /// Periodic tick checking every running `Sync` Queue whose `sync_interval_mins` has elapsed.
    pub async fn tick_sync_queues(&self) {
        let now_min = self.clock.read().unwrap().now().minute_epoch;
        let queues = self.list_queues_snapshot().await;
        let due_ids: Vec<String> = {
            let last_map = self.sync_last_run.lock().unwrap();
            queues
                .into_iter()
                .filter(|q| q.queue_type == QueueType::Sync && q.running)
                .filter(|q| {
                    let interval = q.sync_interval_mins.max(1) as i64;
                    match last_map.get(&q.queue_id).copied() {
                        Some(last) => now_min.saturating_sub(last) >= interval,
                        None => true,
                    }
                })
                .map(|q| q.queue_id)
                .collect()
        };

        for qid in due_ids {
            let has_tasks = self
                .tasks
                .read()
                .await
                .values()
                .any(|e| e.status.queue_id == qid);
            if has_tasks {
                let _ = self.sync_queue_now(&qid).await;
            }
        }
    }
}

#[cfg(test)]
#[path = "sync_queue_tests.rs"]
mod tests;
