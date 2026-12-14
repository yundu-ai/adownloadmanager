use adm_ipc::{is_active_task_status, SegmentDto, TaskStatusDto};
use dioxus::prelude::*;

use crate::format::{format_bytes, format_percent, format_progress_ratio};
use crate::i18n::{tr, Language};

/// Pure proportional geometry for a single segment bar item.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentVisual {
    pub id: u64,
    pub left_pct: f64,
    pub total_pct: f64,
    pub filled_pct: f64,
    pub is_active: bool,
    pub is_done: bool,
    pub label: String,
}

/// Compute proportional `[0..100%]` segment coordinates for work-stealing visualization.
pub fn compute_segment_visuals(
    segments: &[SegmentDto],
    total_bytes: Option<u64>,
) -> Vec<SegmentVisual> {
    if segments.is_empty() {
        return Vec::new();
    }
    let span = total_bytes
        .filter(|&t| t > 0)
        .unwrap_or_else(|| {
            segments
                .iter()
                .map(|s| s.end.saturating_add(1))
                .max()
                .unwrap_or(1)
        })
        .max(1) as f64;

    segments
        .iter()
        .map(|seg| {
            let seg_len = seg.end.saturating_sub(seg.start).saturating_add(1);
            let done_len = seg.current.saturating_sub(seg.start).min(seg_len);
            let left_pct = ((seg.start as f64 / span) * 100.0).clamp(0.0, 100.0);
            let total_pct = ((seg_len as f64 / span) * 100.0).clamp(0.4, 100.0 - left_pct);
            let filled_pct = if seg_len == 0 {
                100.0
            } else {
                ((done_len as f64 / seg_len as f64) * 100.0).clamp(0.0, 100.0)
            };
            let lower = seg.state.to_ascii_lowercase();
            let is_done = lower.contains("done") || lower.contains("complete") || done_len >= seg_len;
            let is_active = !is_done
                && (lower.contains("active") || lower.contains("download") || lower.contains("receiv"));
            SegmentVisual {
                id: seg.id,
                left_pct,
                total_pct,
                filled_pct,
                is_active,
                is_done,
                label: format!("#{} {}–{}", seg.id, format_bytes(seg.start), format_bytes(seg.end)),
            }
        })
        .collect()
}

pub fn render_segment_bar(task: &TaskStatusDto, lang: Language) -> Element {
    let s = tr(lang).inspector;
    let visuals = compute_segment_visuals(&task.segments, task.total_bytes);
    let seg_count = visuals.len();
    let pct_text = format_percent(task.downloaded_bytes, task.total_bytes, &task.status);
    let fallback_ratio = format_progress_ratio(task.downloaded_bytes, task.total_bytes, &task.status);
    let fallback_width = format!("{:.2}%", fallback_ratio * 100.0);
    let task_active = is_active_task_status(&task.status);
    let total_str = task
        .total_bytes
        .map(format_bytes)
        .unwrap_or_else(|| "?".to_string());

    rsx! {
        section { class: "adm-insp-section", "data-testid": "inspector-segment-bar",
            div { class: "adm-insp-section-head",
                span { class: "adm-insp-section-title", "{s.segments_title}" }
                span { class: "adm-insp-stat num", "{pct_text}" }
            }
            div { class: "adm-seg-track", "data-segment-count": "{seg_count}",
                if seg_count == 0 {
                    div {
                        class: "adm-seg-fallback-fill",
                        style: "width: {fallback_width};",
                        if task_active {
                            div { class: "adm-seg-shimmer adm-segment-shimmer" }
                        }
                    }
                } else {
                    for seg in visuals.into_iter() {
                        {
                            let seg_cls = if seg.is_done {
                                "adm-seg-slice is-done"
                            } else if seg.is_active {
                                "adm-seg-slice is-active"
                            } else {
                                "adm-seg-slice is-pending"
                            };
                            let left = format!("{:.3}%", seg.left_pct);
                            let width = format!("{:.3}%", seg.total_pct);
                            let fill_w = format!("{:.2}%", seg.filled_pct);
                            rsx! {
                                div {
                                    key: "seg-{seg.id}",
                                    class: "{seg_cls}",
                                    style: "left: {left}; width: {width};",
                                    title: "{seg.label}",
                                    div {
                                        class: "adm-seg-slice-fill",
                                        style: "width: {fill_w};",
                                    }
                                    if seg.is_active {
                                        div { class: "adm-seg-shimmer adm-segment-shimmer" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "adm-seg-meta num",
                span { "{format_bytes(task.downloaded_bytes)} / {total_str}" }
                span {
                    "{s.workers_label}: {task.active_workers} · {s.splits_label}: {task.total_splits}"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_proportional_segment_geometry_across_done_active_and_pending() {
        let segs = vec![
            SegmentDto {
                id: 0,
                start: 0,
                current: 500,
                end: 499,
                state: "done".into(),
                detail_state: "completed".into(),
                downloaded_bytes: 500,
                speed_bps: 0,
                stolen_from: None,
                worker_id: None,
            },
            SegmentDto {
                id: 1,
                start: 500,
                current: 750,
                end: 999,
                state: "active".into(),
                detail_state: "receiving".into(),
                downloaded_bytes: 250,
                speed_bps: 1024,
                stolen_from: None,
                worker_id: None,
            },
        ];
        let visuals = compute_segment_visuals(&segs, Some(1000));
        assert_eq!(visuals.len(), 2);
        assert!(visuals[0].is_done);
        assert!((visuals[0].left_pct - 0.0).abs() < 0.01);
        assert!((visuals[0].total_pct - 50.0).abs() < 0.01);
        assert!(visuals[1].is_active);
        assert!((visuals[1].left_pct - 50.0).abs() < 0.01);
        assert!((visuals[1].filled_pct - 50.0).abs() < 0.01);
    }
}
