//! Proportional `Segment` progress bar with work-stealing colors (`stolen_from`, `worker_id`) and
//! Media Stream / Live Recording fragment summary.

use adm_desktop_core::format::{format_bytes, format_duration, format_percent};
use adm_desktop_core::i18n::Strings;
use adm_desktop_core::prefs::VisualPreset;
use adm_desktop_core::state::is_live_recording_task;
use adm_ipc::{SegmentDto, TaskStatusDto};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_widget::{ProgressSegment, SegmentedProgressBar, current_theme_tokens};

use crate::theme::AdmWorkbenchColors;
use crate::ui::kit::{card, hstack, muted_text, status_badge, title_text};

pub fn build_progress_segments(
    segments: &[SegmentDto],
    colors: AdmWorkbenchColors,
) -> Vec<ProgressSegment> {
    segments
        .iter()
        .map(|seg| {
            let span = seg.end.saturating_sub(seg.start).max(1);
            let done = seg
                .downloaded_bytes
                .max(seg.current.saturating_sub(seg.start));
            let fraction = (done as f32 / span as f32).clamp(0.0, 1.0);
            let color = match seg.state.as_str() {
                "completed" | "done" => colors.segment_done,
                "downloading" | "active" => {
                    if seg.stolen_from.is_some() {
                        colors.segment_steal
                    } else {
                        colors.segment_active
                    }
                }
                _ => colors.segment_pending,
            };
            ProgressSegment::new(fraction).with_color(color)
        })
        .collect()
}

pub fn segment_bar_node(
    task: &TaskStatusDto,
    preset: VisualPreset,
    s: &'static Strings,
    bar_width: f32,
) -> WidgetNode {
    let tokens = current_theme_tokens();
    let is_dark = tokens.surface_canvas.r < 128;
    let wb = AdmWorkbenchColors::for_dark(is_dark, preset);
    let mut children = Vec::new();

    if is_live_recording_task(task) {
        children.push(hstack(
            vec![
                title_text(s.inspector.segments_title, 12.5),
                status_badge(s.table.live_badge, tokens.status_danger),
            ],
            6.0,
            FlexAlign::SpaceBetween,
        ));
        children.push(muted_text(format!(
            "{} · {}",
            format_duration(task.recorded_duration_secs),
            format_bytes(task.downloaded_bytes)
        )));
        return card(children, 6.0);
    }

    let stolen_count = task
        .segments
        .iter()
        .filter(|sg| sg.stolen_from.is_some())
        .count();
    let mut header_items = vec![title_text(
        format!("{} ({})", s.inspector.segments_title, task.segments.len()),
        12.5,
    )];
    if stolen_count > 0 {
        header_items.push(status_badge(
            format!("stolen ×{stolen_count}"),
            wb.segment_steal,
        ));
    }
    children.push(hstack(header_items, 6.0, FlexAlign::SpaceBetween));

    if task.segments.is_empty() {
        let ratio = task
            .total_bytes
            .filter(|&t| t > 0)
            .map(|t| (task.downloaded_bytes as f32 / t as f32).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        children.push(WidgetNode::component(
            SegmentedProgressBar::new(vec![
                ProgressSegment::new(ratio).with_color(wb.segment_done),
            ])
            .width(bar_width)
            .height(10.0)
            .track_color(wb.segment_pending),
        ));
        children.push(muted_text(format!(
            "{} ({})",
            s.inspector.no_connections,
            format_percent(task.downloaded_bytes, task.total_bytes, &task.status)
        )));
    } else {
        let segs = build_progress_segments(&task.segments, wb);
        // Keep the total inter-segment gap well below the bar width. With thousands of splits
        // a fixed 2px gap exceeds the bar, driving every segment width to zero and spilling
        // thousands of pixels of gap overflow into the surrounding scroll container.
        let gap = if segs.len() > 1 {
            (bar_width * 0.25 / (segs.len() - 1) as f32).min(2.0)
        } else {
            0.0
        };
        children.push(WidgetNode::component(
            SegmentedProgressBar::new(segs)
                .width(bar_width)
                .height(12.0)
                .gap(gap)
                .track_color(wb.segment_pending)
                .fill_color(wb.segment_done),
        ));

        let legend: Vec<String> = task
            .segments
            .iter()
            .take(8)
            .map(|sg| {
                let wid = sg
                    .worker_id
                    .map(|w| format!("W{}", w + 1))
                    .unwrap_or_else(|| format!("#{}", sg.id));
                match sg.stolen_from {
                    Some(src) => format!("{wid}*(←#{src})"),
                    None => wid,
                }
            })
            .collect();
        children.push(muted_text(legend.join(" · ")));
    }

    card(children, 6.0)
}
