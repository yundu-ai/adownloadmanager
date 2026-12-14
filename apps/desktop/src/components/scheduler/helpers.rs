use adm_ipc::{is_active_task_status, QueueCompletionAction, QueueDto, QueueType, TaskStatusDto};
use std::collections::{HashMap, HashSet};

use crate::format::format_duration;
use crate::i18n::{tr, Language};
use crate::state::{
    can_move_task_to_queue, is_completed_status, is_queued_status, is_quota_paused_status,
    DesktopState,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueueTaskCounts {
    pub active: usize,
    pub queued: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrossQueueDropPlan {
    pub movable_ids: Vec<String>,
    pub rejected_completed_names: Vec<String>,
}

/// Move `dragged_id` to `target_id`'s index in `ids`, returning `None` if unchanged or missing.
pub fn reorder_queue_ids(
    ids: &[String],
    dragged_id: &str,
    target_id: &str,
) -> Option<Vec<String>> {
    if dragged_id == target_id {
        return None;
    }
    let from = ids.iter().position(|id| id == dragged_id)?;
    let to = ids.iter().position(|id| id == target_id)?;
    let mut next = ids.to_vec();
    let moved = next.remove(from);
    next.insert(to, moved);
    Some(next)
}

/// Shift `task_id` by `delta` (`-1` up, `+1` down), returning `None` if out of bounds or missing.
pub fn step_queue_id(ids: &[String], task_id: &str, delta: isize) -> Option<Vec<String>> {
    let idx = ids.iter().position(|id| id == task_id)?;
    let target = idx as isize + delta;
    if target < 0 || target >= ids.len() as isize || target as usize == idx {
        return None;
    }
    let mut next = ids.to_vec();
    next.swap(idx, target as usize);
    Some(next)
}

/// Bitmask check for Monday (`0`) through Sunday (`6`).
pub fn is_weekday_enabled(days_mask: u8, day_index: usize) -> bool {
    if day_index >= 7 {
        return false;
    }
    (days_mask & (1u8 << day_index)) != 0
}

/// Flip bit `day_index` (`0..7` = Mon..Sun) in `days_mask`.
pub fn toggle_weekday_bit(days_mask: u8, day_index: usize) -> u8 {
    if day_index >= 7 {
        return days_mask;
    }
    (days_mask ^ (1u8 << day_index)) & 0x7F
}

/// Resolve drag payload when dragging a task row:
/// carries the whole selection if `dragged_task_id` is selected, otherwise only `dragged_task_id`.
pub fn resolve_dragged_task_ids(selected_ids: &[String], dragged_task_id: &str) -> Vec<String> {
    if selected_ids.iter().any(|id| id == dragged_task_id) {
        let mut seen = HashSet::new();
        selected_ids
            .iter()
            .filter(|id| seen.insert((*id).clone()))
            .cloned()
            .collect()
    } else {
        vec![dragged_task_id.to_string()]
    }
}

/// Enforce domain rule when dropping tasks onto a target queue:
/// - Download Queue: rejects completed tasks, moves unfinished tasks not already in target queue.
/// - Sync Queue: accepts both completed and unfinished tasks not already in target queue.
pub fn evaluate_cross_queue_drop(
    tasks: &HashMap<String, TaskStatusDto>,
    dragged_ids: &[String],
    target_queue: &QueueDto,
) -> CrossQueueDropPlan {
    let mut plan = CrossQueueDropPlan::default();
    let mut seen = HashSet::new();
    for tid in dragged_ids {
        if !seen.insert(tid.as_str()) {
            continue;
        }
        let Some(task) = tasks.get(tid) else {
            continue;
        };
        if !can_move_task_to_queue(task, target_queue) {
            if is_completed_status(&task.status) && target_queue.queue_type == QueueType::Download {
                let label = if task.filename.trim().is_empty() {
                    task.task_id.clone()
                } else {
                    task.filename.clone()
                };
                plan.rejected_completed_names.push(label);
            }
            continue;
        }
        if task.queue_id != target_queue.queue_id {
            plan.movable_ids.push(task.task_id.clone());
        }
    }
    plan
}

pub fn quota_usage_pct_u64(used_bytes: u64, limit_bytes: u64, enabled: bool) -> u64 {
    if !enabled || limit_bytes == 0 {
        return 0;
    }
    ((used_bytes as f64 / limit_bytes as f64).clamp(0.0, 1.0) * 100.0).round() as u64
}

pub fn format_quota_usage_percent(used_bytes: u64, limit_bytes: u64, enabled: bool) -> String {
    format!("{}%", quota_usage_pct_u64(used_bytes, limit_bytes, enabled))
}

pub fn format_quota_reset_countdown(enabled: bool, reset_in_secs: u64, lang: Language) -> String {
    let s = tr(lang);
    if !enabled {
        return s.sidebar.quota_disabled.to_string();
    }
    if reset_in_secs == 0 {
        return s.scheduler.quota_reset_ready.to_string();
    }
    format_duration(reset_in_secs)
}

/// Ordered tasks belonging to `queue_id` sorted by `(queue_order, created_at, task_id)`.
pub fn tasks_in_queue_ordered(state: &DesktopState, queue_id: &str) -> Vec<TaskStatusDto> {
    let mut list: Vec<TaskStatusDto> = state
        .tasks
        .values()
        .filter(|t| t.queue_id == queue_id)
        .cloned()
        .collect();
    list.sort_by(|a, b| {
        a.queue_order
            .cmp(&b.queue_order)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.task_id.cmp(&b.task_id))
    });
    list
}

pub fn queue_task_counts(state: &DesktopState, queue_id: &str) -> QueueTaskCounts {
    let mut counts = QueueTaskCounts::default();
    for task in state.tasks.values() {
        if task.queue_id != queue_id {
            continue;
        }
        counts.total += 1;
        if is_active_task_status(&task.status) {
            counts.active += 1;
        } else if is_queued_status(&task.status) {
            counts.queued += 1;
        }
    }
    counts
}

/// Collect all currently `QuotaPaused` tasks from both `QuotaStatus` and live task snapshots.
pub fn quota_paused_tasks(state: &DesktopState) -> Vec<TaskStatusDto> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    if let Some(ref q) = state.quota {
        for tid in &q.quota_paused_task_ids {
            if let Some(task) = state.tasks.get(tid) {
                if seen.insert(task.task_id.clone()) {
                    result.push(task.clone());
                }
            }
        }
    }
    for task in state.tasks.values() {
        if is_quota_paused_status(&task.status) && seen.insert(task.task_id.clone()) {
            result.push(task.clone());
        }
    }
    result.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.task_id.cmp(&b.task_id))
    });
    result
}

/// Platform-aware wake-from-sleep notice: prefers daemon diagnostics note, falls back to localized platform notice.
pub fn resolve_wake_timer_notice(state: &DesktopState, lang: Language) -> String {
    if let Some(note) = state
        .diagnostics
        .as_ref()
        .and_then(|d| d.wake_timer_note.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return note.to_string();
    }
    let s = tr(lang).scheduler;
    #[cfg(target_os = "windows")]
    {
        s.wake_windows_note.to_string()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = adm_platform::platform_wake_timer_capability_note();
        s.wake_unix_privilege_note.to_string()
    }
}

pub fn power_action_label(action: QueueCompletionAction, lang: Language) -> &'static str {
    let s = tr(lang).scheduler;
    match action {
        QueueCompletionAction::None => s.power_none,
        QueueCompletionAction::ExitApp => s.power_exit,
        QueueCompletionAction::Sleep => s.power_sleep,
        QueueCompletionAction::Shutdown => s.power_shutdown,
    }
}

pub fn format_rejected_drop_notice(rejected_names: &[String], lang: Language) -> String {
    let s = tr(lang).scheduler;
    let joined = rejected_names.join(", ");
    format!(
        "{} {} {}",
        s.dnd_completed_rejected_prefix, joined, s.dnd_completed_rejected_suffix
    )
}
