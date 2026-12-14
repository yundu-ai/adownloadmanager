use adm_core::DownloadControl;
use adm_ipc::{DownloadQuotaConfig, Envelope, MessageBody, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tracing::{info, warn};

use crate::manager::queue::{active_count_in_queue, is_active_status};
use crate::manager::DownloadManager;

const SECOND_BUCKET_SENTINEL: i64 = 1_000_000_000;

#[derive(Debug, Clone, Copy)]
pub(crate) struct QuotaTestOverride {
    pub limit_bytes: u64,
    pub window_secs: u64,
}

#[derive(Clone)]
pub(crate) struct QuotaState {
    config: Arc<std::sync::RwLock<DownloadQuotaConfig>>,
    test_override: Arc<std::sync::Mutex<Option<QuotaTestOverride>>>,
    enforce_in_flight: Arc<AtomicBool>,
}

impl QuotaState {
    pub(crate) fn new(initial: DownloadQuotaConfig) -> Self {
        Self {
            config: Arc::new(std::sync::RwLock::new(initial)),
            test_override: Arc::new(std::sync::Mutex::new(None)),
            enforce_in_flight: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn update_config(&self, cfg: DownloadQuotaConfig) {
        *self.config.write().unwrap() = cfg;
    }

    pub(crate) fn set_test_override(&self, limit_bytes: u64, window_secs: u64) {
        *self.test_override.lock().unwrap() = Some(QuotaTestOverride {
            limit_bytes,
            window_secs,
        });
    }

    pub(crate) fn clear_test_override(&self) {
        *self.test_override.lock().unwrap() = None;
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct EffectiveQuota {
    pub enabled: bool,
    pub limit_bytes: u64,
    pub window_secs: u64,
    pub bucket_width_secs: u64,
    pub window_buckets: i64,
}

impl DownloadManager {
    /// Override sliding-window quota limit (bytes) and window duration (seconds) for deterministic tests.
    /// Pass `0` for either field to fall back to `AppSettings.download_quota`.
    pub fn set_quota_test_override(&self, limit_bytes: u64, window_secs: u64) {
        self.quota.set_test_override(limit_bytes, window_secs);
    }

    pub fn clear_quota_test_override(&self) {
        self.quota.clear_test_override();
    }

    pub(crate) fn effective_quota(&self) -> EffectiveQuota {
        let cfg = self.quota.config.read().unwrap().clone();
        let ov = *self.quota.test_override.lock().unwrap();
        let limit_bytes = ov
            .map(|o| o.limit_bytes)
            .filter(|&v| v > 0)
            .unwrap_or_else(|| cfg.limit_mb.saturating_mul(1024 * 1024));
        let window_secs = ov
            .map(|o| o.window_secs)
            .filter(|&v| v > 0)
            .unwrap_or_else(|| (cfg.window_hours.max(1) as u64).saturating_mul(3600));
        let bucket_width_secs = if window_secs < 60 { 1 } else { 60 };
        let window_buckets = window_secs.div_ceil(bucket_width_secs).max(1) as i64;
        EffectiveQuota {
            enabled: cfg.enabled,
            limit_bytes,
            window_secs,
            bucket_width_secs,
            window_buckets,
        }
    }

    fn current_quota_bounds(&self, eq: &EffectiveQuota) -> (i64, i64, i64) {
        let now_secs = self.clock.read().unwrap().unix_secs();
        let width = eq.bucket_width_secs as i64;
        let current_bucket = now_secs.div_euclid(width);
        let min_bucket = current_bucket - eq.window_buckets + 1;
        (now_secs, min_bucket, current_bucket)
    }

    /// Synchronously check whether the global sliding-window Download Quota is currently exhausted.
    pub(crate) fn is_quota_exhausted_sync(&self) -> bool {
        let eq = self.effective_quota();
        if !eq.enabled || eq.limit_bytes == 0 {
            return false;
        }
        let (_, min_bucket, current_bucket) = self.current_quota_bounds(&eq);
        let used = self
            .store
            .sum_quota_bytes_in_range(min_bucket, current_bucket)
            .unwrap_or(0);
        used >= eq.limit_bytes
    }

    /// Record downloaded bytes into the persistent SQLite sliding-window ledger.
    /// Returns `true` if quota is enabled and sliding-window usage has reached or exceeded the limit.
    pub(crate) fn record_quota_bytes_and_check(&self, bytes: u64) -> bool {
        if bytes == 0 {
            return false;
        }
        let eq = self.effective_quota();
        if !eq.enabled {
            return false;
        }
        let (_, min_bucket, current_bucket) = self.current_quota_bounds(&eq);
        if let Err(e) = self.store.record_quota_bytes(current_bucket, bytes) {
            warn!(error = %e, "failed to record quota ledger bytes");
        }
        if eq.limit_bytes == 0 {
            return false;
        }
        let used = self
            .store
            .sum_quota_bytes_in_range(min_bucket, current_bucket)
            .unwrap_or(0);
        used >= eq.limit_bytes
    }

    /// Build a `DownloadControl` wired with both the shared global rate limiter and the
    /// sliding-window Download Quota observer (skipped whenever `quota_exempt` is true).
    pub(crate) fn build_task_control(
        &self,
        speed_limit_bps: Option<u64>,
        quota_exempt: Arc<AtomicBool>,
        live_bytes: Arc<AtomicU64>,
    ) -> DownloadControl {
        let base = DownloadControl::with_global_limiter(
            Some(self.global_limiter.clone()),
            speed_limit_bps,
        );
        let cancel_handle = base.quota_cancel_handle();
        let mgr = self.clone();
        base.with_bytes_observer(Arc::new(move |bytes: u64| {
            if bytes == 0 {
                return;
            }
            live_bytes.fetch_add(bytes, Ordering::Relaxed);
            if quota_exempt.load(Ordering::Relaxed) {
                return;
            }
            if mgr.record_quota_bytes_and_check(bytes) {
                cancel_handle.cancel_for_quota();
                mgr.trigger_quota_enforcement();
            }
        }))
    }

    pub(crate) fn trigger_quota_enforcement(&self) {
        if self
            .quota
            .enforce_in_flight
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let mgr = self.clone();
        tokio::spawn(async move {
            mgr.enforce_quota_limit().await;
            mgr.quota.enforce_in_flight.store(false, Ordering::SeqCst);
        });
    }

    /// Pause all currently active non-exempt tasks into `"quota_paused"` state and broadcast status.
    pub(crate) async fn enforce_quota_limit(&self) {
        if !self.is_quota_exhausted_sync() {
            return;
        }
        let paused_dtos = {
            let mut guard = self.tasks.write().await;
            let mut changed = Vec::new();
            for entry in guard.values_mut() {
                if !entry.status.ignore_quota && is_active_status(&entry.status.status) {
                    if let Some(ctrl) = entry.control.take() {
                        ctrl.cancel_for_quota();
                    }
                    if let Some(flag) = entry.media_cancel.take() {
                        flag.store(true, Ordering::SeqCst);
                    }
                    entry.abort_handles.clear();
                    entry.launch_id = 0;
                    entry.next_retry_at = None;
                    let live = entry.live_bytes.load(Ordering::Relaxed);
                    if live > entry.status.downloaded_bytes {
                        entry.status.downloaded_bytes = match entry.status.total_bytes {
                            Some(tot) => live.min(tot),
                            None => live,
                        };
                    }
                    entry.status.status = "quota_paused".into();
                    entry.status.speed_bps = 0;
                    entry.status.active_workers = 0;
                    let _ = self.store.update_progress(
                        &entry.status.task_id,
                        entry.status.downloaded_bytes,
                        entry.status.total_bytes,
                        entry.status.total_splits,
                        "quota_paused",
                    );
                    info!(task_id = %entry.status.task_id, "task paused due to download quota");
                    changed.push(entry.status.clone());
                }
            }
            changed
        };

        for dto in &paused_dtos {
            self.broadcast_task_progress(dto);
        }
        if !paused_dtos.is_empty() {
            self.broadcast_quota_status().await;
        }
    }

    /// Compute the current sliding-window `QuotaStatus` IPC payload.
    pub async fn quota_status_message(&self) -> MessageBody {
        let eq = self.effective_quota();
        let (now_secs, min_bucket, current_bucket) = self.current_quota_bounds(&eq);
        let buckets = self
            .store
            .list_quota_buckets_in_range(min_bucket, current_bucket)
            .unwrap_or_default();
        let used_bytes: u64 = buckets.iter().map(|(_, b)| *b).sum();
        let remaining_bytes = eq.limit_bytes.saturating_sub(used_bytes);
        let reset_in_secs = compute_reset_in_secs(&eq, now_secs, used_bytes, &buckets);

        let mut quota_paused_task_ids: Vec<String> = {
            let guard = self.tasks.read().await;
            guard
                .values()
                .filter(|e| e.status.status == "quota_paused")
                .map(|e| e.status.task_id.clone())
                .collect()
        };
        quota_paused_task_ids.sort();

        MessageBody::QuotaStatus {
            enabled: eq.enabled,
            used_bytes,
            limit_bytes: eq.limit_bytes,
            remaining_bytes,
            window_secs: eq.window_secs,
            reset_in_secs,
            quota_paused_task_ids,
        }
    }

    pub(crate) async fn broadcast_quota_status(&self) {
        let body = self.quota_status_message().await;
        let _ = self
            .events_tx
            .send(Envelope::request(self.next_seq(), body));
    }

    /// Called periodically by the scheduler tick and on `UpdateSettings`:
    /// - Prunes expired quota buckets in SQLite.
    /// - Enforces quota if exhausted (e.g., quota newly enabled or lowered).
    /// - Auto-resumes ONLY `"quota_paused"` tasks (NEVER user `"paused"` tasks!) when headroom returns.
    pub async fn tick_quota_window(&self) {
        let eq = self.effective_quota();
        let (_, min_bucket, _) = self.current_quota_bounds(&eq);
        if eq.bucket_width_secs == 60 {
            let _ = self.store.prune_quota_before(min_bucket);
        } else if min_bucket > SECOND_BUCKET_SENTINEL {
            let _ = self
                .store
                .prune_quota_in_range(SECOND_BUCKET_SENTINEL, min_bucket);
        }

        if self.is_quota_exhausted_sync() {
            self.enforce_quota_limit().await;
            return;
        }

        let quota_paused_ids: Vec<String> = {
            let guard = self.tasks.read().await;
            let mut items: Vec<(i64, i64, String)> = guard
                .values()
                .filter(|e| e.status.status == "quota_paused")
                .map(|e| (e.status.queue_order, e.created_at, e.status.task_id.clone()))
                .collect();
            items.sort();
            items.into_iter().map(|(_, _, id)| id).collect()
        };

        let mut resumed_any = false;
        for tid in quota_paused_ids {
            if self.resume_quota_paused_task(&tid).await {
                resumed_any = true;
            }
        }

        // Also pump any running queues whose queued tasks were waiting for quota headroom.
        let queued_queues: Vec<String> = {
            let guard = self.tasks.read().await;
            let mut qids: Vec<String> = guard
                .values()
                .filter(|e| e.status.status == "queued" && e.next_retry_at.is_none())
                .map(|e| e.status.queue_id.clone())
                .collect();
            qids.sort();
            qids.dedup();
            qids
        };
        for qid in queued_queues {
            self.pump_queue(&qid).await;
        }

        if resumed_any {
            self.broadcast_quota_status().await;
        }
    }

    async fn resume_quota_paused_task(&self, task_id: &str) -> bool {
        let default_policy = self.settings().await.conflict_policy;
        let (launch_spec, broadcast_dto) = {
            let queues_guard = self.queues.read().await;
            let mut tasks_guard = self.tasks.write().await;
            let Some(entry_ref) = tasks_guard.get(task_id) else {
                return false;
            };
            if entry_ref.status.status != "quota_paused" {
                return false;
            }
            if !entry_ref.status.ignore_quota && self.is_quota_exhausted_sync() {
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
}

fn compute_reset_in_secs(
    eq: &EffectiveQuota,
    now_secs: i64,
    used_bytes: u64,
    buckets: &[(i64, u64)],
) -> u64 {
    if !eq.enabled || buckets.is_empty() {
        return 0;
    }
    let width = eq.bucket_width_secs as i64;
    if eq.limit_bytes > 0 && used_bytes >= eq.limit_bytes {
        let mut freed = 0u64;
        for &(bucket, bytes) in buckets {
            freed = freed.saturating_add(bytes);
            if used_bytes.saturating_sub(freed) < eq.limit_bytes {
                let expires_at = (bucket + eq.window_buckets) * width;
                return (expires_at - now_secs).max(1) as u64;
            }
        }
        let last_bucket = buckets.last().map(|(b, _)| *b).unwrap_or(0);
        let expires_at = (last_bucket + eq.window_buckets) * width;
        return (expires_at - now_secs).max(1) as u64;
    }
    let oldest = buckets[0].0;
    let expires_at = (oldest + eq.window_buckets) * width;
    (expires_at - now_secs).max(0) as u64
}
