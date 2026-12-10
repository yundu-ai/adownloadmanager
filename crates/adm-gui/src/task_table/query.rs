use adm_ipc::TaskStatusDto;
use std::cmp::Ordering;

use crate::sidebar::{matches_filter, SidebarFilter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Filename,
    Category,
    Size,
    Progress,
    Speed,
    Eta,
    AddedAt,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

pub fn task_progress_fraction(t: &TaskStatusDto) -> f32 {
    if t.task_kind == "media"
        && !t.segments.is_empty()
        && !t.status.starts_with("completed")
    {
        let done = t.segments.iter().filter(|sg| sg.state == "completed").count();
        (done as f32 / t.segments.len() as f32).clamp(0.0, 1.0)
    } else {
        match t.total_bytes {
            Some(tot) if tot > 0 => (t.downloaded_bytes as f32 / tot as f32).clamp(0.0, 1.0),
            _ => {
                if t.status.starts_with("completed") {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

pub fn compute_eta_secs(downloaded: u64, total: Option<u64>, speed_bps: u64) -> Option<u64> {
    let total = total?;
    if downloaded >= total {
        return Some(0);
    }
    if speed_bps == 0 {
        return None;
    }
    let remaining = total.saturating_sub(downloaded);
    Some(remaining.div_ceil(speed_bps))
}

pub fn format_eta(downloaded: u64, total: Option<u64>, speed_bps: u64) -> String {
    let Some(secs) = compute_eta_secs(downloaded, total, speed_bps) else {
        return "—".to_string();
    };
    if secs == 0 {
        return "0s".to_string();
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}h {m:02}m {s:02}s")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

/// Format a Unix epoch timestamp (UTC `YYYY-MM-DD HH:MM`) without external chrono dependency.
pub fn format_timestamp(epoch_secs: i64) -> String {
    if epoch_secs <= 0 {
        return "—".to_string();
    }
    let days = epoch_secs.div_euclid(86_400);
    let secs_of_day = epoch_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    // Howard Hinnant's civil-from-days algorithm
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02} {hour:02}:{min:02}")
}

pub fn filter_and_sort_tasks<'a>(
    tasks: &'a [TaskStatusDto],
    filter: &SidebarFilter,
    query: &str,
    sort_col: SortColumn,
    sort_dir: SortDir,
) -> Vec<&'a TaskStatusDto> {
    let q = query.trim().to_ascii_lowercase();
    let mut visible: Vec<&TaskStatusDto> = tasks
        .iter()
        .filter(|t| matches_filter(filter, t))
        .filter(|t| {
            q.is_empty()
                || t.filename.to_ascii_lowercase().contains(&q)
                || t.url.to_ascii_lowercase().contains(&q)
                || t.category.to_ascii_lowercase().contains(&q)
                || t.status.to_ascii_lowercase().contains(&q)
        })
        .collect();

    visible.sort_by(|a, b| {
        let ord = match sort_col {
            SortColumn::Filename => a
                .filename
                .to_ascii_lowercase()
                .cmp(&b.filename.to_ascii_lowercase()),
            SortColumn::Category => a
                .category
                .to_ascii_lowercase()
                .cmp(&b.category.to_ascii_lowercase()),
            SortColumn::Size => a
                .total_bytes
                .unwrap_or(a.downloaded_bytes)
                .cmp(&b.total_bytes.unwrap_or(b.downloaded_bytes)),
            SortColumn::Progress => task_progress_fraction(a)
                .partial_cmp(&task_progress_fraction(b))
                .unwrap_or(Ordering::Equal),
            SortColumn::Speed => a.speed_bps.cmp(&b.speed_bps),
            SortColumn::Eta => {
                let ea = compute_eta_secs(a.downloaded_bytes, a.total_bytes, a.speed_bps)
                    .unwrap_or(u64::MAX);
                let eb = compute_eta_secs(b.downloaded_bytes, b.total_bytes, b.speed_bps)
                    .unwrap_or(u64::MAX);
                ea.cmp(&eb)
            }
            SortColumn::AddedAt => a.created_at.cmp(&b.created_at),
            SortColumn::Status => a.status.cmp(&b.status),
        };
        match sort_dir {
            SortDir::Asc => ord,
            SortDir::Desc => ord.reverse(),
        }
    });
    visible
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
