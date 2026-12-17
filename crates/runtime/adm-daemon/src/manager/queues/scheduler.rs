use adm_ipc::{
    Envelope, MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, DEFAULT_MAX_RETRIES, DEFAULT_RETRY_INTERVAL_SECS,
    DEFAULT_SYNC_INTERVAL_MINS, MAIN_QUEUE_ID,
};
use adm_platform::WakeTimerStatus;
use adm_store::{unix_now, StoredQueue};
use std::sync::Arc;
use tracing::{info, warn};
use uuid::Uuid;

pub use crate::manager::clock::{
    clock_time_from_unix_secs, compute_next_wake_unix_secs, parse_hhmm, parse_iso_date, Clock,
    ClockTime, FakeClock, SystemClock,
};
use crate::manager::clock::schedule_matches_edge;
use crate::manager::DownloadManager;

#[derive(Debug, Default)]
pub struct ConfigureQueueInput {
    pub queue_id: String,
    pub name: Option<String>,
    pub queue_type: Option<QueueType>,
    pub max_concurrent: Option<usize>,
    pub sync_interval_mins: Option<u32>,
    pub retry_interval_secs: Option<u64>,
    pub max_retries: Option<u32>,
    pub schedule: Option<QueueScheduleDto>,
    pub completion_action: Option<QueueCompletionAction>,
    pub completion_command: Option<String>,
    pub force_shutdown: Option<bool>,
}

impl DownloadManager {
    pub fn set_clock(&self, clock: Arc<dyn Clock>) {
        *self.clock.write().unwrap() = clock;
        self.quota.mark_custom_clock();
    }

    pub async fn create_queue(
        &self,
        name: String,
        max_concurrent: Option<usize>,
        queue_type: QueueType,
        sync_interval_mins: Option<u32>,
    ) -> Result<Vec<QueueDto>, String> {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err("queue name cannot be empty".into());
        }
        let slug: String = trimmed
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let base_id = slug.trim_matches('_').to_string();
        let queue_id = {
            let guard = self.queues.read().await;
            let mut candidate = if base_id.is_empty() || base_id == MAIN_QUEUE_ID {
                format!("q_{}", &Uuid::new_v4().simple().to_string()[..8])
            } else {
                base_id
            };
            while guard.contains_key(&candidate) {
                candidate = format!("{candidate}_{}", &Uuid::new_v4().simple().to_string()[..4]);
            }
            candidate
        };
        let now = unix_now();
        let limit = max_concurrent
            .unwrap_or(DEFAULT_MAIN_QUEUE_MAX_CONCURRENT)
            .max(1);
        let sync_mins = sync_interval_mins
            .unwrap_or(DEFAULT_SYNC_INTERVAL_MINS)
            .max(1);
        let dto = QueueDto {
            queue_id: queue_id.clone(),
            name: trimmed.clone(),
            queue_type,
            max_concurrent: limit,
            running: true,
            sync_interval_mins: sync_mins,
            retry_interval_secs: DEFAULT_RETRY_INTERVAL_SECS,
            max_retries: DEFAULT_MAX_RETRIES,
            schedule: QueueScheduleDto::default(),
            completion_action: QueueCompletionAction::None,
            completion_command: None,
            force_shutdown: false,
        };
        let stored = StoredQueue {
            queue_id: queue_id.clone(),
            name: trimmed,
            queue_type: dto.queue_type,
            max_concurrent: limit,
            running: true,
            sync_interval_mins: dto.sync_interval_mins,
            retry_interval_secs: dto.retry_interval_secs,
            max_retries: dto.max_retries,
            schedule: dto.schedule.clone(),
            completion_action: dto.completion_action,
            completion_command: dto.completion_command.clone(),
            force_shutdown: dto.force_shutdown,
            created_at: now,
            updated_at: now,
        };
        self.store.upsert_queue(&stored).map_err(|e| e.to_string())?;
        self.queues.write().await.insert(queue_id, dto);
        let snapshot = self.list_queues_snapshot().await;
        self.broadcast_queue_list(snapshot.clone());
        Ok(snapshot)
    }

    pub async fn configure_queue(&self, input: ConfigureQueueInput) -> Result<Vec<QueueDto>, String> {
        let queue_id = input.queue_id.clone();
        if queue_id == MAIN_QUEUE_ID && input.queue_type == Some(QueueType::Sync) {
            return Err("built-in Main Queue cannot be converted to a Sync Queue".into());
        }
        let (stored, should_pump) = {
            let mut guard = self.queues.write().await;
            let q = guard
                .get_mut(&queue_id)
                .ok_or_else(|| format!("unknown queue_id: {queue_id}"))?;
            if let Some(n) = input
                .name
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                q.name = n;
            }
            if let Some(qt) = input.queue_type {
                q.queue_type = qt;
            }
            let mut increased = false;
            if let Some(limit) = input.max_concurrent {
                let norm = limit.max(1);
                if norm > q.max_concurrent {
                    increased = true;
                }
                q.max_concurrent = norm;
            }
            if let Some(mins) = input.sync_interval_mins {
                q.sync_interval_mins = mins.max(1);
            }
            if let Some(secs) = input.retry_interval_secs {
                q.retry_interval_secs = secs;
            }
            if let Some(retries) = input.max_retries {
                q.max_retries = retries;
            }
            if let Some(sched) = input.schedule {
                q.schedule = sched;
            }
            if let Some(act) = input.completion_action {
                q.completion_action = act;
            }
            if let Some(cmd) = input.completion_command {
                let trimmed = cmd.trim().to_string();
                q.completion_command = (!trimmed.is_empty()).then_some(trimmed);
            }
            if let Some(force) = input.force_shutdown {
                q.force_shutdown = force;
            }
            let now = unix_now();
            (
                StoredQueue {
                    queue_id: q.queue_id.clone(),
                    name: q.name.clone(),
                    queue_type: q.queue_type,
                    max_concurrent: q.max_concurrent,
                    running: q.running,
                    sync_interval_mins: q.sync_interval_mins,
                    retry_interval_secs: q.retry_interval_secs,
                    max_retries: q.max_retries,
                    schedule: q.schedule.clone(),
                    completion_action: q.completion_action,
                    completion_command: q.completion_command.clone(),
                    force_shutdown: q.force_shutdown,
                    created_at: now,
                    updated_at: now,
                },
                increased,
            )
        };
        self.store.upsert_queue(&stored).map_err(|e| e.to_string())?;
        if should_pump {
            self.pump_queue(&queue_id).await;
        }
        self.refresh_wake_timers().await;
        let snapshot = self.list_queues_snapshot().await;
        self.broadcast_queue_list(snapshot.clone());
        Ok(snapshot)
    }

    pub async fn delete_queue(&self, queue_id: &str) -> Result<Vec<QueueDto>, String> {
        if queue_id == MAIN_QUEUE_ID {
            return Err("cannot delete built-in Main Queue".into());
        }
        let existed = self.queues.write().await.remove(queue_id).is_some();
        if !existed {
            return Err(format!("unknown queue_id: {queue_id}"));
        }
        self.store
            .delete_queue(queue_id)
            .map_err(|e| e.to_string())?;
        self.sync_last_run.lock().unwrap().remove(queue_id);
        {
            let mut tasks = self.tasks.write().await;
            for entry in tasks.values_mut() {
                if entry.status.queue_id == queue_id {
                    entry.status.queue_id = MAIN_QUEUE_ID.to_string();
                }
            }
        }
        self.pump_queue(MAIN_QUEUE_ID).await;
        self.refresh_wake_timers().await;
        let snapshot = self.list_queues_snapshot().await;
        self.broadcast_queue_list(snapshot.clone());
        Ok(snapshot)
    }

    pub async fn reorder_queue_tasks(
        &self,
        queue_id: &str,
        ordered_task_ids: &[String],
    ) -> Result<(), String> {
        if !self.queues.read().await.contains_key(queue_id) {
            return Err(format!("unknown queue_id: {queue_id}"));
        }
        let mut updated_pairs: Vec<(String, i64)> = Vec::new();
        {
            let ordered_set: std::collections::HashSet<&str> =
                ordered_task_ids.iter().map(String::as_str).collect();
            let mut tasks = self.tasks.write().await;
            let mut next_order = 1i64;
            for tid in ordered_task_ids {
                if let Some(entry) = tasks.get_mut(tid) {
                    if entry.status.queue_id == queue_id {
                        entry.status.queue_order = next_order;
                        updated_pairs.push((tid.clone(), next_order));
                        next_order += 1;
                    }
                }
            }
            let mut rest: Vec<(i64, String)> = tasks
                .values()
                .filter(|e| {
                    e.status.queue_id == queue_id
                        && !ordered_set.contains(e.status.task_id.as_str())
                })
                .map(|e| (e.status.queue_order, e.status.task_id.clone()))
                .collect();
            rest.sort();
            for (_, tid) in rest {
                if let Some(entry) = tasks.get_mut(&tid) {
                    entry.status.queue_order = next_order;
                    updated_pairs.push((tid, next_order));
                    next_order += 1;
                }
            }
        }
        let _ = self.store.update_task_queue_orders_batch(&updated_pairs);
        let list = self.list_tasks_snapshot().await;
        let _ = self
            .events_tx
            .send(Envelope::request(self.next_seq(), MessageBody::TaskList { tasks: list }));
        Ok(())
    }

    /// Auto-start every queue configured with `start_on_startup == true` and arm OS wake timers.
    pub async fn run_startup_queues(&self) -> Vec<String> {
        let queues = self.list_queues_snapshot().await;
        let mut started = Vec::new();
        for q in queues {
            if q.schedule.start_on_startup {
                info!(queue_id = %q.queue_id, "auto-starting queue configured with start_on_startup");
                if self.start_queue(&q.queue_id).await.is_some() {
                    started.push(q.queue_id);
                }
            }
        }
        let _ = self.run_startup_grabbers().await;
        self.refresh_wake_timers().await;
        started
    }

    /// Arm or cancel the OS wake-from-sleep timer for the earliest scheduled queue or grabber project.
    pub async fn refresh_wake_timers(&self) {
        let now = self.clock.read().unwrap().now();
        let queues = self.list_queues_snapshot().await;
        let queue_earliest = queues
            .iter()
            .filter_map(|q| compute_next_wake_unix_secs(&q.schedule, now))
            .min();
        let grabber_earliest = self.earliest_grabber_wake_unix_secs(now).await;
        let earliest = match (queue_earliest, grabber_earliest) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };

        let prev = *self.last_scheduled_wake.lock().unwrap();
        if earliest == prev {
            return;
        }
        match earliest {
            Some(ts) => match self.platform.schedule_wake_timer(ts) {
                Ok(WakeTimerStatus::Scheduled { wake_at_unix_secs }) => {
                    info!(wake_at_unix_secs, "armed OS wake-from-sleep timer");
                    *self.last_scheduled_wake.lock().unwrap() = Some(wake_at_unix_secs);
                }
                Ok(WakeTimerStatus::RequiresPrivilege { note }) => {
                    info!(wake_at_unix_secs = ts, %note, "OS wake timer requires elevated privilege");
                    *self.last_scheduled_wake.lock().unwrap() = Some(ts);
                }
                Ok(WakeTimerStatus::Unavailable { note }) => {
                    info!(wake_at_unix_secs = ts, %note, "OS wake timer unavailable");
                    *self.last_scheduled_wake.lock().unwrap() = None;
                }
                Err(e) => {
                    warn!(wake_at_unix_secs = ts, error = %e, "failed to schedule OS wake timer");
                }
            },
            None => {
                if let Err(e) = self.platform.cancel_wake_timer() {
                    warn!(error = %e, "failed to cancel OS wake timer");
                }
                *self.last_scheduled_wake.lock().unwrap() = None;
            }
        }
    }

    /// Evaluate quota rollover, offer expiry, retry timers, scheduled start/stop windows, and Sync Queues.
    pub async fn tick_queue_schedules(&self) {
        self.tick_quota_window().await;
        self.expire_stale_offers().await;
        self.tick_retry_timers().await;

        let now = self.clock.read().unwrap().now();
        let queues = self.list_queues_snapshot().await;

        for q in queues {
            if q.schedule.start_enabled
                && self.try_fire_schedule_edge(&q.queue_id, "start", &q.schedule, &q.schedule.start_time, now)
            {
                info!(queue_id = %q.queue_id, "scheduled start triggered");
                if !q.schedule.recurring {
                    let mut sched = q.schedule.clone();
                    sched.start_enabled = false;
                    let _ = self
                        .configure_queue(ConfigureQueueInput {
                            queue_id: q.queue_id.clone(),
                            schedule: Some(sched),
                            ..Default::default()
                        })
                        .await;
                }
                let _ = self.start_queue(&q.queue_id).await;
            }
            if q.schedule.stop_enabled
                && self.try_fire_schedule_edge(&q.queue_id, "stop", &q.schedule, &q.schedule.stop_time, now)
            {
                info!(queue_id = %q.queue_id, "scheduled stop triggered");
                if !q.schedule.recurring {
                    let mut sched = q.schedule.clone();
                    sched.stop_enabled = false;
                    let _ = self
                        .configure_queue(ConfigureQueueInput {
                            queue_id: q.queue_id.clone(),
                            schedule: Some(sched),
                            ..Default::default()
                        })
                        .await;
                }
                let _ = self.stop_queue(&q.queue_id).await;
            }
        }

        self.tick_sync_queues().await;
        self.tick_grabber_schedules().await;
    }

    pub(crate) fn try_fire_schedule_edge(
        &self,
        queue_id: &str,
        kind: &str,
        schedule: &QueueScheduleDto,
        time_str: &str,
        now: ClockTime,
    ) -> bool {
        if !schedule_matches_edge(schedule, time_str, now) {
            return false;
        }
        let key = format!("{kind}:{queue_id}");
        let mut guard = self.schedule_last_fired.lock().unwrap();
        if guard.get(&key).copied() == Some(now.minute_epoch) {
            return false;
        }
        guard.insert(key, now.minute_epoch);
        true
    }
}
