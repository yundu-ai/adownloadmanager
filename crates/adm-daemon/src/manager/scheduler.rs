use adm_ipc::{
    Envelope, MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, DEFAULT_MAX_RETRIES, DEFAULT_RETRY_INTERVAL_SECS,
    DEFAULT_SYNC_INTERVAL_MINS, MAIN_QUEUE_ID,
};
use adm_platform::{local_wall_clock, utc_wall_clock_from_unix_secs};
pub use adm_platform::LocalWallClock as ClockTime;
use adm_store::{unix_now, StoredQueue};
use std::sync::{Arc, Mutex};
use tracing::info;
use uuid::Uuid;

use super::DownloadManager;

pub trait Clock: Send + Sync {
    fn now(&self) -> ClockTime;
}

#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> ClockTime {
        local_wall_clock()
    }
}

/// Deterministic controllable clock for automated scheduler tests.
#[derive(Debug)]
pub struct FakeClock {
    current: Mutex<ClockTime>,
}

impl FakeClock {
    pub fn new(weekday: u8, hour: u8, minute: u8, minute_epoch: i64) -> Self {
        Self {
            current: Mutex::new(ClockTime {
                weekday: weekday % 7,
                hour: hour % 24,
                minute: minute % 60,
                minute_epoch,
            }),
        }
    }

    pub fn set(&self, weekday: u8, hour: u8, minute: u8, minute_epoch: i64) {
        *self.current.lock().unwrap() = ClockTime {
            weekday: weekday % 7,
            hour: hour % 24,
            minute: minute % 60,
            minute_epoch,
        };
    }
}

impl Clock for FakeClock {
    fn now(&self) -> ClockTime {
        *self.current.lock().unwrap()
    }
}

pub fn clock_time_from_unix_secs(epoch_secs: i64) -> ClockTime {
    utc_wall_clock_from_unix_secs(epoch_secs)
}

pub fn parse_hhmm(raw: &str) -> Option<(u8, u8)> {
    let (h, m) = raw.trim().split_once(':')?;
    let hh = h.trim().parse::<u8>().ok()?;
    let mm = m.trim().parse::<u8>().ok()?;
    (hh < 24 && mm < 60).then_some((hh, mm))
}

fn schedule_matches(time_str: &str, days_mask: u8, now: ClockTime) -> bool {
    let Some((hh, mm)) = parse_hhmm(time_str) else {
        return false;
    };
    let day_bit = 1u8 << (now.weekday % 7);
    (days_mask & day_bit) != 0 && now.hour == hh && now.minute == mm
}

impl DownloadManager {
    pub fn set_clock(&self, clock: Arc<dyn Clock>) {
        *self.clock.write().unwrap() = clock;
    }

    pub async fn create_queue(
        &self,
        name: String,
        max_concurrent: Option<usize>,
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
        let dto = QueueDto {
            queue_id: queue_id.clone(),
            name: trimmed.clone(),
            queue_type: QueueType::Download,
            max_concurrent: limit,
            running: true,
            sync_interval_mins: DEFAULT_SYNC_INTERVAL_MINS,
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

    pub async fn configure_queue(
        &self,
        queue_id: &str,
        name: Option<String>,
        max_concurrent: Option<usize>,
        schedule: Option<QueueScheduleDto>,
        completion_action: Option<QueueCompletionAction>,
    ) -> Result<Vec<QueueDto>, String> {
        let (stored, should_pump) = {
            let mut guard = self.queues.write().await;
            let q = guard
                .get_mut(queue_id)
                .ok_or_else(|| format!("unknown queue_id: {queue_id}"))?;
            if let Some(n) = name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                q.name = n;
            }
            let mut increased = false;
            if let Some(limit) = max_concurrent {
                let norm = limit.max(1);
                if norm > q.max_concurrent {
                    increased = true;
                }
                q.max_concurrent = norm;
            }
            if let Some(sched) = schedule {
                q.schedule = sched;
            }
            if let Some(act) = completion_action {
                q.completion_action = act;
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
            self.pump_queue(queue_id).await;
        }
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
        {
            let mut tasks = self.tasks.write().await;
            for entry in tasks.values_mut() {
                if entry.status.queue_id == queue_id {
                    entry.status.queue_id = MAIN_QUEUE_ID.to_string();
                }
            }
        }
        self.pump_queue(MAIN_QUEUE_ID).await;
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
            // Assign any remaining tasks in this queue after the explicitly ordered list.
            let mut rest: Vec<(i64, String)> = tasks
                .values()
                .filter(|e| {
                    e.status.queue_id == queue_id
                        && !ordered_task_ids.iter().any(|id| id == &e.status.task_id)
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
        for (tid, order) in updated_pairs {
            let _ = self.store.update_task_queue_order(&tid, order);
        }
        let list = self.list_tasks_snapshot().await;
        let _ = self
            .events_tx
            .send(Envelope::request(self.next_seq(), MessageBody::TaskList { tasks: list }));
        Ok(())
    }

    /// Evaluate every Queue's scheduled start/stop windows against the injected `Clock`.
    pub async fn tick_queue_schedules(&self) {
        let now = self.clock.read().unwrap().now();
        let queues = self.list_queues_snapshot().await;

        for q in queues {
            if q.schedule.start_enabled
                && self.try_fire_schedule_edge(&q.queue_id, "start", &q.schedule.start_time, q.schedule.days_mask, now)
            {
                info!(queue_id = %q.queue_id, "scheduled start triggered");
                if !q.schedule.recurring {
                    let mut sched = q.schedule.clone();
                    sched.start_enabled = false;
                    let _ = self.configure_queue(&q.queue_id, None, None, Some(sched), None).await;
                }
                let _ = self.start_queue(&q.queue_id).await;
            }
            if q.schedule.stop_enabled
                && self.try_fire_schedule_edge(&q.queue_id, "stop", &q.schedule.stop_time, q.schedule.days_mask, now)
            {
                info!(queue_id = %q.queue_id, "scheduled stop triggered");
                if !q.schedule.recurring {
                    let mut sched = q.schedule.clone();
                    sched.stop_enabled = false;
                    let _ = self.configure_queue(&q.queue_id, None, None, Some(sched), None).await;
                }
                let _ = self.stop_queue(&q.queue_id).await;
            }
        }
    }

    fn try_fire_schedule_edge(
        &self,
        queue_id: &str,
        kind: &str,
        time_str: &str,
        days_mask: u8,
        now: ClockTime,
    ) -> bool {
        if !schedule_matches(time_str, days_mask, now) {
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
