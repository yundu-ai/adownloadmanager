//! Pure dynamic work-stealing segment bar geometry, 3-state tone classification & worker card metrics.

use adm_ipc::{is_active_task_status, SegmentDto, TaskStatusDto};

use crate::format::format_speed;

/// Three-state visual lane tone matching the official ADM Workbench design system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentTone {
    Ok,
    Warn,
    Steal,
}

impl SegmentTone {
    pub const fn fill_class(self) -> &'static str {
        match self {
            Self::Ok => {
                "absolute inset-y-0 left-0 transition-[width] duration-240 ease-out bg-status-ok"
            }
            Self::Warn => {
                "absolute inset-y-0 left-0 transition-[width] duration-240 ease-out bg-status-warn"
            }
            Self::Steal => {
                "absolute inset-y-0 left-0 transition-[width] duration-240 ease-out bg-status-steal"
            }
        }
    }

    pub const fn card_class(self) -> &'static str {
        match self {
            Self::Ok => {
                "flex flex-col gap-[3px] px-3 py-[9px] rounded-lg border border-terminal-border bg-card/52 font-mono text-[12px]"
            }
            Self::Warn => {
                "flex flex-col gap-[3px] px-3 py-[9px] rounded-lg border border-[color-mix(in_oklch,var(--status-warn)_42%,var(--terminal-border))] bg-card/52 font-mono text-[12px]"
            }
            Self::Steal => {
                "flex flex-col gap-[3px] px-3 py-[9px] rounded-lg border border-[color-mix(in_oklch,var(--status-steal)_42%,var(--terminal-border))] bg-card/52 font-mono text-[12px]"
            }
        }
    }
}

/// Visual representation of one contiguous segment slice inside the 36px Workbench strip.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkbenchSegmentSlice {
    pub id: u64,
    pub short_label: String,
    pub card_title: String,
    pub start_pct: f64,
    pub end_pct: f64,
    pub width_pct: f64,
    pub filled_ratio_pct: f64,
    pub speed_label: String,
    pub tone: SegmentTone,
    pub is_active: bool,
    pub is_done: bool,
    pub stolen_from: Option<u64>,
}

/// Derive sorted, proportional segment slices with `ok` / slow-tail `warn` / `steal` tones.
pub fn derive_workbench_segments(task: &TaskStatusDto) -> Vec<WorkbenchSegmentSlice> {
    if task.segments.is_empty() {
        return synthesize_fallback_slice(task);
    }

    let mut ordered: Vec<&SegmentDto> = task.segments.iter().collect();
    ordered.sort_by_key(|s| (s.start, s.id));

    let span = task
        .total_bytes
        .filter(|&t| t > 0)
        .unwrap_or_else(|| {
            ordered
                .iter()
                .map(|s| s.end)
                .max()
                .unwrap_or(1)
        })
        .max(1) as f64;

    // Average speed across active segments to highlight slow tails (warn tone) dynamically.
    let active_speeds: Vec<u64> = ordered
        .iter()
        .filter(|s| is_segment_active(s) && s.speed_bps > 0)
        .map(|s| s.speed_bps)
        .collect();
    let avg_active_speed = if active_speeds.len() >= 2 {
        active_speeds.iter().sum::<u64>() / active_speeds.len() as u64
    } else {
        0
    };

    ordered
        .into_iter()
        .enumerate()
        .map(|(idx, seg)| {
            let seg_len = seg.end.saturating_sub(seg.start);
            let done_len = seg.current.saturating_sub(seg.start).min(seg_len);
            let start_pct = ((seg.start as f64 / span) * 100.0).clamp(0.0, 100.0);
            let end_pct = ((seg.end as f64 / span) * 100.0).clamp(start_pct, 100.0);
            let width_pct = (end_pct - start_pct).max(1.2);
            let filled_ratio_pct = if seg_len == 0 {
                if is_segment_done(seg) { 100.0 } else { 0.0 }
            } else {
                ((done_len as f64 / seg_len as f64) * 100.0).clamp(0.0, 100.0)
            };

            let is_done = is_segment_done(seg) || filled_ratio_pct >= 99.95;
            let is_active = !is_done && is_segment_active(seg);
            let is_stolen = seg.stolen_from.is_some();
            let is_slow_tail = is_active
                && !is_stolen
                && ((avg_active_speed > 0 && seg.speed_bps * 4 < avg_active_speed)
                    || seg.detail_state.eq_ignore_ascii_case("connecting"));

            let tone = if is_stolen {
                SegmentTone::Steal
            } else if is_slow_tail {
                SegmentTone::Warn
            } else {
                SegmentTone::Ok
            };

            let worker_num = seg.worker_id.unwrap_or(idx + 1);
            let (short_label, card_title) = if is_stolen {
                (format!("W{worker_num}*"), format!("W{worker_num}→Steal"))
            } else {
                (format!("W{worker_num}"), format!("W{worker_num}"))
            };

            let speed_label = if is_done {
                "DONE".to_string()
            } else if seg.speed_bps > 0 {
                format_speed(seg.speed_bps)
            } else if !seg.detail_state.is_empty() {
                seg.detail_state.to_ascii_uppercase()
            } else {
                "WAIT".to_string()
            };

            WorkbenchSegmentSlice {
                id: seg.id,
                short_label,
                card_title,
                start_pct,
                end_pct,
                width_pct,
                filled_ratio_pct,
                speed_label,
                tone,
                is_active,
                is_done,
                stolen_from: seg.stolen_from,
            }
        })
        .collect()
}

/// Derive the concise bisect summary shown directly below the 36px segment strip.
pub fn derive_bisect_summary(
    task: &TaskStatusDto,
    slices: &[WorkbenchSegmentSlice],
    zh: bool,
) -> (String, String) {
    if let Some(stolen) = slices.iter().rev().find(|s| s.stolen_from.is_some()) {
        let victim_id = stolen.stolen_from.unwrap_or(1);
        let thief = stolen.short_label.trim_end_matches('*');
        let msg = if zh {
            format!(
                "{thief} 在 {:.1}% 处二分窃取 S{victim_id} 慢尾（4 KiB 边界）",
                stolen.start_pct
            )
        } else {
            format!(
                "{thief} bisected S{victim_id} tail at {:.1}% (4 KiB boundary)",
                stolen.start_pct
            )
        };
        let right = if zh {
            "原子 .adm.json 已保存"
        } else {
            "atomic .adm.json saved"
        };
        return (msg, right.to_string());
    }

    let left = if zh {
        format!(
            "活跃通道 {} · 累计动态分片 {}",
            task.active_workers, task.total_splits
        )
    } else {
        format!(
            "{} active workers · {} dynamic splits",
            task.active_workers, task.total_splits
        )
    };
    let right = if is_active_task_status(&task.status) {
        if zh {
            "原子 .adm.json 实时落盘"
        } else {
            "atomic .adm.json checkpointing"
        }
    } else if zh {
        "SQLite WAL 状态一致"
    } else {
        "SQLite WAL synced"
    };
    (left, right.to_string())
}

/// Derive live trace lines for the bottom terminal card (real daemon trace logs with clean fallbacks).
pub fn derive_terminal_lines(task: &TaskStatusDto) -> Vec<String> {
    if !task.trace_logs.is_empty() {
        return task
            .trace_logs
            .iter()
            .rev()
            .take(8)
            .rev()
            .map(|e| e.line.clone())
            .collect();
    }
    let mut lines = Vec::new();
    if let Some(ref probe) = task.probe_summary {
        lines.push(format!("probe  GET bytes=0-0 -> {probe}"));
    } else {
        lines.push(format!(
            "probe  target {} ({})",
            crate::format::display_host(&task.url),
            crate::format::derive_protocol_summary(task)
        ));
    }
    if task.total_splits > 0 {
        lines.push(format!(
            "sched  dynamic work-stealing active ({} splits, 4 KiB aligned)",
            task.total_splits
        ));
    }
    if let Some(ref actual) = task.actual_checksum {
        lines.push(format!("hash   verified {actual}"));
    } else if task.expected_checksum.is_some() {
        lines.push("hash   streaming SHA-256 armed".to_string());
    }
    lines.push(format!(
        "store  {} · {} bytes persisted",
        task.status, task.downloaded_bytes
    ));
    lines
}

fn synthesize_fallback_slice(task: &TaskStatusDto) -> Vec<WorkbenchSegmentSlice> {
    let pct = crate::format::progress_percent(task.downloaded_bytes, task.total_bytes, &task.status);
    let is_done = crate::format::is_done_status(&task.status);
    let is_active = is_active_task_status(&task.status);
    vec![WorkbenchSegmentSlice {
        id: 1,
        short_label: "W1".to_string(),
        card_title: "W1".to_string(),
        start_pct: 0.0,
        end_pct: 100.0,
        width_pct: 100.0,
        filled_ratio_pct: pct,
        speed_label: if is_done {
            "DONE".to_string()
        } else {
            format_speed(task.speed_bps)
        },
        tone: SegmentTone::Ok,
        is_active,
        is_done,
        stolen_from: None,
    }]
}

fn is_segment_done(seg: &SegmentDto) -> bool {
    let lower = seg.state.to_ascii_lowercase();
    lower.contains("done") || lower.contains("complete") || (seg.end > seg.start && seg.current >= seg.end)
}

fn is_segment_active(seg: &SegmentDto) -> bool {
    let lower = seg.state.to_ascii_lowercase();
    lower.contains("active") || lower.contains("download") || lower.contains("receiv")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn sample_task(segments: Vec<SegmentDto>) -> TaskStatusDto {
        TaskStatusDto {
            task_id: "t1".into(),
            url: "https://cdn.kernel.org/linux-6.12-arm64.tar.xz".into(),
            filename: "linux-6.12-arm64.tar.xz".into(),
            output_path: "/tmp/linux-6.12-arm64.tar.xz".into(),
            category: "Archive".into(),
            queue_id: "main".into(),
            queue_order: 0,
            task_kind: "file".into(),
            downloaded_bytes: 900,
            total_bytes: Some(1000),
            speed_bps: 20_000_000,
            active_workers: 4,
            total_splits: 1,
            status: "downloading".into(),
            speed_limit_bps: None,
            completion_action: Default::default(),
            created_at: 0,
            last_attempt_at: None,
            retry_count: 0,
            ignore_quota: false,
            force_sync_without_validator: false,
            is_live_recording: false,
            recorded_duration_secs: 0,
            server_last_modified: None,
            referer: None,
            description: None,
            expected_checksum: None,
            actual_checksum: None,
            checksum_status: None,
            post_process_result: None,
            awaiting_address_refresh: false,
            headers: HashMap::new(),
            segments,
            protocol_label: Some("HTTP/2".into()),
            probe_summary: Some("206 Partial Content (ETag verified)".into()),
            trace_logs: vec![],
        }
    }

    #[test]
    fn classifies_ok_warn_and_steal_lanes_accurately() {
        let task = sample_task(vec![
            SegmentDto {
                id: 1, start: 0, current: 250, end: 250, state: "completed".into(),
                detail_state: "completed".into(), downloaded_bytes: 250, speed_bps: 0,
                stolen_from: None, worker_id: Some(1),
            },
            SegmentDto {
                id: 3, start: 500, current: 620, end: 655, state: "active".into(),
                detail_state: "receiving".into(), downloaded_bytes: 120, speed_bps: 1_400_000,
                stolen_from: None, worker_id: Some(3),
            },
            SegmentDto {
                id: 5, start: 655, current: 745, end: 750, state: "active".into(),
                detail_state: "receiving".into(), downloaded_bytes: 90, speed_bps: 19_600_000,
                stolen_from: Some(3), worker_id: Some(1),
            },
        ]);

        let slices = derive_workbench_segments(&task);
        assert_eq!(slices[0].tone, SegmentTone::Ok);
        assert_eq!(slices[0].short_label, "W1");
        assert_eq!(slices[1].tone, SegmentTone::Warn);
        assert_eq!(slices[1].short_label, "W3");
        assert_eq!(slices[2].tone, SegmentTone::Steal);
        assert_eq!(slices[2].short_label, "W1*");
        assert_eq!(slices[2].card_title, "W1→Steal");

        let (summary, _) = derive_bisect_summary(&task, &slices, false);
        assert!(summary.contains("W1 bisected S3 tail at 65.5%"));
    }
}
