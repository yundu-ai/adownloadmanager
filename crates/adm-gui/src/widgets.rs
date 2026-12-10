use adm_ipc::SegmentDto;
use eframe::egui;

use crate::i18n::tr;

/// IDM-style real-time dynamic segmentation visualizer showing every `[start, current, end)` slice
/// for BOTH byte-range work-stealing downloads and parallel HLS/DASH multi-segment downloads.
pub fn draw_segment_visualizer(
    ui: &mut egui::Ui,
    lang: &str,
    total_bytes: Option<u64>,
    segments: &[SegmentDto],
) {
    let s = tr(lang);
    let prog = &s.progress;
    let desired = egui::vec2(ui.available_width().max(200.0), 32.0);
    let (rect, _resp) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(30, 41, 59));
    painter.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(71, 85, 105)),
        egui::StrokeKind::Inside,
    );

    let scale_max = segments
        .iter()
        .map(|seg| seg.end)
        .max()
        .or(total_bytes)
        .filter(|&v| v > 0);

    let Some(total_span) = scale_max else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            prog.seg_wait_hint.as_str(),
            egui::FontId::proportional(12.0),
            egui::Color32::from_rgb(148, 163, 184),
        );
        return;
    };

    if segments.is_empty() {
        painter.rect_filled(rect.shrink(1.0), 3.0, egui::Color32::from_rgb(22, 163, 74));
        return;
    }

    let width = rect.width();
    let draw_dividers = segments.len() <= 128;
    for seg in segments {
        let x0 = rect.left() + (seg.start as f32 / total_span as f32) * width;
        let x_cur = rect.left() + (seg.current as f32 / total_span as f32) * width;
        let x1 = rect.left() + (seg.end as f32 / total_span as f32) * width;

        if x_cur > x0 {
            let color = match seg.state.as_str() {
                "completed" => egui::Color32::from_rgb(34, 197, 94),
                "active" => egui::Color32::from_rgb(56, 189, 248),
                _ => egui::Color32::from_rgb(250, 204, 21),
            };
            let fill = egui::Rect::from_min_max(
                egui::pos2(x0, rect.top() + 2.0),
                egui::pos2(x_cur.min(x1).max(x0 + 1.5), rect.bottom() - 2.0),
            );
            painter.rect_filled(fill, 0.0, color);
        }

        if draw_dividers {
            painter.line_segment(
                [egui::pos2(x0, rect.top()), egui::pos2(x0, rect.bottom())],
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(15, 23, 42)),
            );
        }
    }

    let active_list: Vec<&SegmentDto> = segments.iter().filter(|sg| sg.state == "active").collect();
    ui.horizontal_wrapped(|ui| {
        ui.small(prog.legend.as_str());
        ui.colored_label(
            egui::Color32::from_rgb(56, 189, 248),
            prog.legend_active.as_str(),
        );
        ui.colored_label(
            egui::Color32::from_rgb(34, 197, 94),
            prog.legend_done.as_str(),
        );
        ui.colored_label(
            egui::Color32::from_rgb(250, 204, 21),
            prog.legend_pending.as_str(),
        );
        ui.small(format!("({} {})", segments.len(), prog.total_segments_suffix));
        if !active_list.is_empty() {
            let chips: Vec<String> = active_list
                .iter()
                .take(12)
                .map(|sg| {
                    if sg.end.saturating_sub(sg.start) > 1024 {
                        format!(
                            "#{}({}/{})",
                            sg.id,
                            format_bytes(sg.current.saturating_sub(sg.start)),
                            format_bytes(sg.end.saturating_sub(sg.start))
                        )
                    } else {
                        format!("#{}", sg.id)
                    }
                })
                .collect();
            let extra = if active_list.len() > 12 {
                format!(" +{}", active_list.len() - 12)
            } else {
                String::new()
            };
            ui.colored_label(
                egui::Color32::from_rgb(125, 211, 252),
                format!(
                    "| {} ({}): {}{}",
                    prog.workers_label,
                    active_list.len(),
                    chips.join(" "),
                    extra
                ),
            );
        }
    });
}

pub fn format_bytes(b: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let f = b as f64;
    if f >= GB {
        format!("{:.2} GB", f / GB)
    } else if f >= MB {
        format!("{:.2} MB", f / MB)
    } else if f >= KB {
        format!("{:.1} KB", f / KB)
    } else {
        format!("{b} B")
    }
}

pub fn infer_name(url: &str) -> String {
    url.split('?')
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("download.bin")
        .to_string()
}
