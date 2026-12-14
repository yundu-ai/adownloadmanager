use adm_ipc::{
    is_active_task_status, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType,
    TaskStatusDto, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, DEFAULT_MAX_RETRIES,
    DEFAULT_RETRY_INTERVAL_SECS, DEFAULT_SYNC_INTERVAL_MINS, MAIN_QUEUE_ID,
};

pub fn default_main_queue() -> QueueDto {
    QueueDto {
        queue_id: MAIN_QUEUE_ID.into(),
        name: "Main Queue".into(),
        queue_type: QueueType::Download,
        max_concurrent: DEFAULT_MAIN_QUEUE_MAX_CONCURRENT,
        running: true,
        sync_interval_mins: DEFAULT_SYNC_INTERVAL_MINS,
        retry_interval_secs: DEFAULT_RETRY_INTERVAL_SECS,
        max_retries: DEFAULT_MAX_RETRIES,
        schedule: QueueScheduleDto::default(),
        completion_action: QueueCompletionAction::None,
        completion_command: None,
        force_shutdown: false,
    }
}
use std::cmp::Ordering;
use std::collections::HashMap;

use super::{DesktopState, SidebarFilter};
use crate::format::{format_progress_ratio, parent_dir_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortColumn {
    Filename,
    Category,
    Queue,
    Size,
    Progress,
    Speed,
    Eta,
    Status,
    #[default]
    CreatedAt,
    LastAttemptAt,
    SavePath,
    Referer,
    Description,
}

impl SortColumn {
    pub fn from_column_key(key: &str) -> Option<Self> {
        match key {
            "filename" => Some(Self::Filename),
            "category" => Some(Self::Category),
            "queue" => Some(Self::Queue),
            "size" => Some(Self::Size),
            "progress" => Some(Self::Progress),
            "speed" => Some(Self::Speed),
            "eta" => Some(Self::Eta),
            "status" => Some(Self::Status),
            "created_at" => Some(Self::CreatedAt),
            "last_attempt_at" => Some(Self::LastAttemptAt),
            "save_path" => Some(Self::SavePath),
            "referer" => Some(Self::Referer),
            "description" => Some(Self::Description),
            _ => None,
        }
    }

    pub fn column_key(self) -> &'static str {
        match self {
            Self::Filename => "filename",
            Self::Category => "category",
            Self::Queue => "queue",
            Self::Size => "size",
            Self::Progress => "progress",
            Self::Speed => "speed",
            Self::Eta => "eta",
            Self::Status => "status",
            Self::CreatedAt => "created_at",
            Self::LastAttemptAt => "last_attempt_at",
            Self::SavePath => "save_path",
            Self::Referer => "referer",
            Self::Description => "description",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDirection {
    Asc,
    #[default]
    Desc,
}

impl SortDirection {
    pub fn flip(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SidebarCounts {
    pub all: usize,
    pub active: usize,
    pub queued: usize,
    pub completed: usize,
    pub paused: usize,
    pub by_category: HashMap<String, usize>,
    pub by_queue: HashMap<String, usize>,
}

pub fn is_completed_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower.starts_with("completed") || lower == "skipped"
}

pub fn is_queued_status(status: &str) -> bool {
    status.to_ascii_lowercase().starts_with("queued")
}

pub fn is_quota_paused_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower == "quota_paused" || lower == "quota paused"
}

pub fn is_paused_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower.starts_with("paused")
        || is_quota_paused_status(&lower)
        || lower == "conflict"
        || is_failed_status(&lower)
}

pub fn is_failed_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower.starts_with("failed") || lower.starts_with("error")
}

pub fn is_live_recording_task(task: &TaskStatusDto) -> bool {
    task.is_live_recording || task.status.eq_ignore_ascii_case("recording")
}

/// Domain rule guard: completed tasks can ONLY move into Sync Queues, NEVER into Download Queues.
pub fn can_move_task_to_queue(task: &TaskStatusDto, queue: &QueueDto) -> bool {
    if is_completed_status(&task.status) && queue.queue_type == QueueType::Download {
        return false;
    }
    true
}

/// Batch variant of the queue move guard: returns `false` if ANY selected task violates the rule.
pub fn can_move_tasks_to_queue(tasks: &[&TaskStatusDto], queue: &QueueDto) -> bool {
    !tasks.is_empty() && tasks.iter().all(|t| can_move_task_to_queue(t, queue))
}

pub fn task_eta_secs(task: &TaskStatusDto) -> Option<u64> {
    if task.speed_bps == 0 {
        return None;
    }
    let total = task.total_bytes?;
    let remaining = total.saturating_sub(task.downloaded_bytes);
    Some(remaining / task.speed_bps)
}

impl DesktopState {
    pub fn sidebar_counts(&self) -> SidebarCounts {
        let mut counts = SidebarCounts::default();
        for id in &self.task_order {
            let Some(task) = self.tasks.get(id) else {
                continue;
            };
            counts.all += 1;
            if is_active_task_status(&task.status) {
                counts.active += 1;
            } else if is_queued_status(&task.status) {
                counts.queued += 1;
            } else if is_completed_status(&task.status) {
                counts.completed += 1;
            } else if is_paused_status(&task.status) {
                counts.paused += 1;
            }

            if !task.category.is_empty() {
                *counts.by_category.entry(task.category.clone()).or_insert(0) += 1;
            }
            if !task.queue_id.is_empty() {
                *counts.by_queue.entry(task.queue_id.clone()).or_insert(0) += 1;
            }
        }
        counts
    }

    pub fn visible_tasks(&self) -> Vec<&TaskStatusDto> {
        let query = self.search_query.trim().to_ascii_lowercase();
        let mut rows: Vec<&TaskStatusDto> = self
            .task_order
            .iter()
            .filter_map(|id| self.tasks.get(id))
            .filter(|task| matches_filter(task, &self.filter))
            .filter(|task| matches_query(task, &query))
            .collect();

        let dir = self.sort_direction;
        let col = self.sort_column;
        rows.sort_by(|a, b| {
            let ord = compare_tasks(a, b, col);
            let ordered = match dir {
                SortDirection::Asc => ord,
                SortDirection::Desc => ord.reverse(),
            };
            ordered.then_with(|| a.task_id.cmp(&b.task_id))
        });
        rows
    }

    pub fn total_speed_bps(&self) -> u64 {
        self.tasks
            .values()
            .filter(|t| is_active_task_status(&t.status))
            .map(|t| t.speed_bps)
            .sum()
    }

    /// Aggregate progress `[0.0, 1.0]` across currently active tasks with known total sizes.
    pub fn aggregate_active_progress(&self) -> Option<f64> {
        let mut downloaded: u64 = 0;
        let mut total: u64 = 0;
        for task in self.tasks.values() {
            if is_active_task_status(&task.status) {
                if let Some(t) = task.total_bytes {
                    if t > 0 {
                        downloaded = downloaded.saturating_add(task.downloaded_bytes.min(t));
                        total = total.saturating_add(t);
                    }
                }
            }
        }
        if total == 0 {
            None
        } else {
            Some((downloaded as f64 / total as f64).clamp(0.0, 1.0))
        }
    }

    pub fn toggle_sort(&mut self, column: SortColumn) {
        if self.sort_column == column {
            self.sort_direction = self.sort_direction.flip();
        } else {
            self.sort_column = column;
            self.sort_direction = match column {
                SortColumn::Filename
                | SortColumn::Status
                | SortColumn::Queue
                | SortColumn::Category
                | SortColumn::SavePath
                | SortColumn::Referer
                | SortColumn::Description => SortDirection::Asc,
                _ => SortDirection::Desc,
            };
        }
    }

    pub fn select_single(&mut self, task_id: &str) {
        if self.tasks.contains_key(task_id) {
            self.selected_ids = vec![task_id.to_string()];
            self.active_inspector_id = Some(task_id.to_string());
        }
    }

    pub fn toggle_select(&mut self, task_id: &str) {
        if !self.tasks.contains_key(task_id) {
            return;
        }
        if let Some(pos) = self.selected_ids.iter().position(|id| id == task_id) {
            self.selected_ids.remove(pos);
            if self.active_inspector_id.as_deref() == Some(task_id) {
                self.active_inspector_id = self.selected_ids.last().cloned();
            }
        } else {
            self.selected_ids.push(task_id.to_string());
            self.active_inspector_id = Some(task_id.to_string());
        }
    }

    pub fn select_range_in_visible(&mut self, target_id: &str) {
        let visible_ids: Vec<String> = self
            .visible_tasks()
            .into_iter()
            .map(|t| t.task_id.clone())
            .collect();
        let Some(end_idx) = visible_ids.iter().position(|id| id == target_id) else {
            return;
        };
        let anchor_idx = self
            .active_inspector_id
            .as_deref()
            .or_else(|| self.selected_ids.last().map(String::as_str))
            .and_then(|anchor| visible_ids.iter().position(|id| id == anchor))
            .unwrap_or(end_idx);

        let (lo, hi) = if anchor_idx <= end_idx {
            (anchor_idx, end_idx)
        } else {
            (end_idx, anchor_idx)
        };
        self.selected_ids = visible_ids[lo..=hi].to_vec();
        self.active_inspector_id = Some(target_id.to_string());
    }

    pub fn select_all_visible(&mut self) {
        let ids: Vec<String> = self
            .visible_tasks()
            .into_iter()
            .map(|t| t.task_id.clone())
            .collect();
        self.active_inspector_id = ids.first().cloned();
        self.selected_ids = ids;
    }

    pub fn clear_selection(&mut self) {
        self.selected_ids.clear();
        self.active_inspector_id = None;
    }

    pub fn is_selected(&self, task_id: &str) -> bool {
        self.selected_ids.iter().any(|id| id == task_id)
    }

    pub fn queue_name<'a>(&'a self, queue_id: &'a str) -> &'a str {
        self.queues
            .iter()
            .find(|q| q.queue_id == queue_id)
            .map(|q| q.name.as_str())
            .unwrap_or(queue_id)
    }

    pub fn total_active_connections(&self) -> usize {
        self.tasks
            .values()
            .filter(|t| is_active_task_status(&t.status))
            .map(|t| t.active_workers)
            .sum()
    }

    pub fn apply_task_trace(&mut self, payload: adm_ipc::TaskTracePayload) {
        if let Some(existing) = self.tasks.get_mut(&payload.task_id) {
            if let Some(proto) = payload.protocol_label {
                existing.protocol_label = Some(proto);
            }
            if let Some(probe) = payload.probe_summary {
                existing.probe_summary = Some(probe);
            }
            if !payload.entries.is_empty() {
                existing.trace_logs.extend(payload.entries);
                if existing.trace_logs.len() > 64 {
                    let drain = existing.trace_logs.len() - 64;
                    existing.trace_logs.drain(0..drain);
                }
            }
        }
    }
}

fn matches_filter(task: &TaskStatusDto, filter: &SidebarFilter) -> bool {
    match filter {
        SidebarFilter::All => true,
        SidebarFilter::Active => is_active_task_status(&task.status),
        SidebarFilter::Queued => is_queued_status(&task.status),
        SidebarFilter::Completed => is_completed_status(&task.status),
        SidebarFilter::Paused => is_paused_status(&task.status),
        SidebarFilter::Category(cat) => task.category.eq_ignore_ascii_case(cat),
        SidebarFilter::Queue(qid) => task.queue_id == *qid,
    }
}

fn matches_query(task: &TaskStatusDto, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    task.filename.to_ascii_lowercase().contains(query_lower)
        || task.url.to_ascii_lowercase().contains(query_lower)
        || task.category.to_ascii_lowercase().contains(query_lower)
        || task.output_path.to_ascii_lowercase().contains(query_lower)
        || task
            .referer
            .as_deref()
            .is_some_and(|r| r.to_ascii_lowercase().contains(query_lower))
        || task
            .description
            .as_deref()
            .is_some_and(|d| d.to_ascii_lowercase().contains(query_lower))
}

fn compare_tasks(a: &TaskStatusDto, b: &TaskStatusDto, col: SortColumn) -> Ordering {
    match col {
        SortColumn::Filename => a
            .filename
            .to_ascii_lowercase()
            .cmp(&b.filename.to_ascii_lowercase()),
        SortColumn::Category => a
            .category
            .to_ascii_lowercase()
            .cmp(&b.category.to_ascii_lowercase()),
        SortColumn::Queue => a
            .queue_id
            .cmp(&b.queue_id)
            .then_with(|| a.queue_order.cmp(&b.queue_order)),
        SortColumn::Size => a
            .total_bytes
            .unwrap_or(a.downloaded_bytes)
            .cmp(&b.total_bytes.unwrap_or(b.downloaded_bytes)),
        SortColumn::Progress => {
            let pa = format_progress_ratio(a.downloaded_bytes, a.total_bytes, &a.status);
            let pb = format_progress_ratio(b.downloaded_bytes, b.total_bytes, &b.status);
            pa.partial_cmp(&pb).unwrap_or(Ordering::Equal)
        }
        SortColumn::Speed => a.speed_bps.cmp(&b.speed_bps),
        SortColumn::Eta => {
            let ea = task_eta_secs(a).unwrap_or(u64::MAX);
            let eb = task_eta_secs(b).unwrap_or(u64::MAX);
            ea.cmp(&eb)
        }
        SortColumn::Status => a.status.cmp(&b.status),
        SortColumn::CreatedAt => a.created_at.cmp(&b.created_at),
        SortColumn::LastAttemptAt => a
            .last_attempt_at
            .unwrap_or(0)
            .cmp(&b.last_attempt_at.unwrap_or(0)),
        SortColumn::SavePath => parent_dir_of(&a.output_path)
            .to_ascii_lowercase()
            .cmp(&parent_dir_of(&b.output_path).to_ascii_lowercase()),
        SortColumn::Referer => a
            .referer
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .cmp(&b.referer.as_deref().unwrap_or("").to_ascii_lowercase()),
        SortColumn::Description => a
            .description
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .cmp(&b.description.as_deref().unwrap_or("").to_ascii_lowercase()),
    }
}
