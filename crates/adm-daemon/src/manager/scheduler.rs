use adm_ipc::{
    Envelope, MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, MAIN_QUEUE_ID,
};
use adm_platform::PowerAction;
use adm_store::{unix_now, StoredQueue};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::{info, warn};
use uuid::Uuid;

use super::queue::is_active_status;
use super::DownloadManager;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockTime {
    /// Day of week: 0 = Monday .. 6 = Sunday.
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub minute_epoch: i64,
}

pub trait Clock: Send + Sync {
    fn now(&self) -> ClockTime;
}

#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> ClockTime {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        clock_time_from_unix_secs(secs)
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
    let days = epoch_secs.div_euclid(86_400);
    // 1970-01-01 was Thursday (index 3 when Mon=0..Sun=6).
    let weekday = (days + 3).rem_euclid(7) as u8;
    let secs_of_day = epoch_secs.rem_euclid(86_400);
    let hour = (secs_of_day / 3600) as u8;
    let minute = ((secs_of_day % 3600) / 60) as u8;
    ClockTime {
        weekday,
        hour,
        minute,
        minute_epoch: epoch_secs.div_euclid(60),
    }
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

pub(crate) fn to_platform_power_action(action: QueueCompletionAction) -> Option<PowerAction> {
    match action {
        QueueCompletionAction::None => None,
        QueueCompletionAction::ExitApp => Some(PowerAction::ExitApp),
        QueueCompletionAction::Sleep => Some(PowerAction::Sleep),
        QueueCompletionAction::Shutdown => Some(PowerAction::Shutdown),
    }
}

impl DownloadManager {
    pub fn set_clock(&self, clock: Arc<dyn Clock>) {
        *self.clock.write().unwrap() = clock;
    }

    pub fn set_power_countdown_secs(&self, secs: u64) {
        self.power_countdown_secs
            .store(secs, std::sync::atomic::Ordering::SeqCst);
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
            max_concurrent: limit,
            running: true,
            schedule: QueueScheduleDto::default(),
            completion_action: QueueCompletionAction::None,
        };
        let stored = StoredQueue {
            queue_id: queue_id.clone(),
            name: trimmed,
            max_concurrent: limit,
            running: true,
            schedule: dto.schedule.clone(),
            completion_action: dto.completion_action,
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
                    max_concurrent: q.max_concurrent,
                    running: q.running,
                    schedule: q.schedule.clone(),
                    completion_action: q.completion_action,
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
                && schedule_matches(&q.schedule.start_time, q.schedule.days_mask, now)
            {
                let key = format!("start:{}", q.queue_id);
                let already_fired = self
                    .schedule_last_fired
                    .lock()
                    .unwrap()
                    .get(&key)
                    .copied()
                    == Some(now.minute_epoch);
                if !already_fired {
                    self.schedule_last_fired
                        .lock()
                        .unwrap()
                        .insert(key, now.minute_epoch);
                    info!(queue_id = %q.queue_id, "scheduled start triggered");
                    if !q.schedule.recurring {
                        let mut sched = q.schedule.clone();
                        sched.start_enabled = false;
                        let _ = self
                            .configure_queue(&q.queue_id, None, None, Some(sched), None)
                            .await;
                    }
                    let _ = self.start_queue(&q.queue_id).await;
                }
            }

            if q.schedule.stop_enabled
                && schedule_matches(&q.schedule.stop_time, q.schedule.days_mask, now)
            {
                let key = format!("stop:{}", q.queue_id);
                let already_fired = self
                    .schedule_last_fired
                    .lock()
                    .unwrap()
                    .get(&key)
                    .copied()
                    == Some(now.minute_epoch);
                if !already_fired {
                    self.schedule_last_fired
                        .lock()
                        .unwrap()
                        .insert(key, now.minute_epoch);
                    info!(queue_id = %q.queue_id, "scheduled stop triggered");
                    if !q.schedule.recurring {
                        let mut sched = q.schedule.clone();
                        sched.stop_enabled = false;
                        let _ = self
                            .configure_queue(&q.queue_id, None, None, Some(sched), None)
                            .await;
                    }
                    let _ = self.stop_queue(&q.queue_id).await;
                }
            }
        }
    }

    /// Check if all tasks in `queue_id` are finished and trigger its configured post-completion power action.
    pub(crate) async fn check_queue_completion_action(&self, queue_id: &str) {
        let (action, q_name) = {
            let guard = self.queues.read().await;
            let Some(q) = guard.get(queue_id) else {
                return;
            };
            if q.completion_action == QueueCompletionAction::None {
                return;
            }
            (q.completion_action, q.name.clone())
        };

        let all_done = {
            let tasks = self.tasks.read().await;
            let mut completed_any = false;
            let mut pending_or_active = false;
            for entry in tasks.values() {
                if entry.status.queue_id != queue_id {
                    continue;
                }
                if is_active_status(&entry.status.status) || entry.status.status == "queued" {
                    pending_or_active = true;
                    break;
                }
                if entry.status.status.starts_with("completed") {
                    completed_any = true;
                }
            }
            completed_any && !pending_or_active
        };

        if all_done {
            self.trigger_power_action_countdown(format!("queue:{q_name}"), action)
                .await;
        }
    }

    pub(crate) async fn trigger_power_action_countdown(
        &self,
        source: String,
        action: QueueCompletionAction,
    ) {
        let Some(platform_action) = to_platform_power_action(action) else {
            return;
        };
        let countdown_id = Uuid::new_v4().to_string();
        let secs = self
            .power_countdown_secs
            .load(std::sync::atomic::Ordering::SeqCst);

        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.pending_power_actions
            .lock()
            .unwrap()
            .insert(countdown_id.clone(), cancel_flag.clone());

        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::PowerActionCountdown {
                countdown_id: countdown_id.clone(),
                source: source.clone(),
                action,
                remaining_secs: secs,
            },
        ));

        let mgr = self.clone();
        tokio::spawn(async move {
            let mut remaining = secs;
            while remaining > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                remaining = remaining.saturating_sub(1);
                if remaining > 0 {
                    let _ = mgr.events_tx.send(Envelope::request(
                        mgr.next_seq(),
                        MessageBody::PowerActionCountdown {
                            countdown_id: countdown_id.clone(),
                            source: source.clone(),
                            action,
                            remaining_secs: remaining,
                        },
                    ));
                }
            }

            let removed = mgr
                .pending_power_actions
                .lock()
                .unwrap()
                .remove(&countdown_id);
            if removed.is_none() || cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            info!(%source, ?platform_action, "executing post-completion power action");
            if let Err(e) = mgr.platform.power_action(platform_action) {
                warn!(error = %e, "power action failed");
            }
        });
    }

    pub fn cancel_power_action(&self, countdown_id: &str) -> bool {
        let removed = self
            .pending_power_actions
            .lock()
            .unwrap()
            .remove(countdown_id);
        let Some(flag) = removed else {
            return false;
        };
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::PowerActionCancelled {
                countdown_id: countdown_id.to_string(),
            },
        ));
        true
    }
}
