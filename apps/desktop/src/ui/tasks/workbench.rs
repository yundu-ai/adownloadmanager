//! Forest & Pale-Lime Workbench task view featuring task list, dynamic `Segment` work-stealing
//! visualization, Worker metrics cards, and live Daemon Trace terminal log stream.

use adm_desktop_core::format::{format_bytes, format_percent, format_speed};
use adm_desktop_core::i18n::localize_status;
use ironside_core::component::WidgetNode;
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::theme::AdmWorkbenchColors;
use crate::ui::inspector::InspectorDrawer;
use crate::ui::inspector::segment_bar::segment_bar_node;
use crate::ui::kit::{
    body_text, card, divider, hstack, muted_text, nav_item, status_badge, title_text, vstack,
};

fn truncate_list_label(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

pub fn workbench_view_node(ctx: &AppCtx, inspector: &InspectorDrawer) -> WidgetNode {
    let st = ctx.state.get();
    let s = ctx.strings();
    let tokens = current_theme_tokens();
    let is_dark = tokens.surface_canvas.r < 128;
    let wb = AdmWorkbenchColors::for_dark(is_dark, st.ui.preset);

    let visible = st.visible_tasks();
    let active_task = st
        .active_inspector_id
        .as_ref()
        .and_then(|id| st.tasks.get(id))
        .or_else(|| st.selected_ids.first().and_then(|id| st.tasks.get(id)))
        .or_else(|| visible.first().copied())
        .cloned();

    // Left task list column
    let mut list_items = vec![title_text(
        format!("{} ({})", s.sidebar.filter_all, visible.len()),
        13.0,
    )];
    if visible.is_empty() {
        list_items.push(muted_text(s.table.empty_title));
    } else {
        for task in visible.iter().take(60) {
            let is_sel = active_task
                .as_ref()
                .is_some_and(|cur| cur.task_id == task.task_id);
            let tid = task.task_id.clone();
            let c = ctx.clone();
            let short_name = truncate_list_label(&task.filename, 11);
            let label = format!(
                "{} · {}",
                short_name,
                format_percent(task.downloaded_bytes, task.total_bytes, &task.status),
            );
            list_items.push(nav_item(label, is_sel, move || {
                c.update_state(|state| {
                    state.select_single(&tid);
                });
            }));
        }
    }

    let left_col = vstack(list_items, 4.0).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            main_align: FlexAlign::Start,
            cross_align: FlexAlign::Stretch,
            gap: 4.0,
        })),
        width: Some(320.0),
        padding: Some(Insets::all(10.0)),
        overflow: Some(Overflow::Auto),
        background_color: Some(tokens.surface_panel),
        border: Some(Border {
            width: 1.0,
            color: tokens.border_normal,
            style: BorderStyle::Solid,
        }),
        corner_radius: Some(8.0),
        ..Style::default()
    });

    // Right workbench telemetry pane
    let right_pane = if let Some(task) = active_task {
        let workers_card = card(
            vec![
                muted_text(s.inspector.workers_label),
                title_text(format!("{}", task.active_workers), 18.0),
                muted_text(format!(
                    "{}: {}",
                    s.inspector.splits_label, task.total_splits
                )),
            ],
            3.0,
        );
        let speed_card = card(
            vec![
                muted_text(s.table.col_speed),
                title_text(format_speed(task.speed_bps), 18.0),
                muted_text(
                    task.protocol_label
                        .clone()
                        .unwrap_or_else(|| "HTTP/2".into()),
                ),
            ],
            3.0,
        );
        let size_card = card(
            vec![
                muted_text(s.table.col_size),
                title_text(format_bytes(task.downloaded_bytes), 18.0),
                muted_text(
                    task.total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "—".into()),
                ),
            ],
            3.0,
        );

        let mut trace_lines = vec![WidgetNode::text("DAEMON TRACE").with_style(Style {
            color: Some(wb.segment_steal),
            font_size: Some(11.0),
            ..Style::empty()
        })];
        if let Some(ref probe) = task.probe_summary {
            trace_lines.push(WidgetNode::text(probe.clone()).with_style(Style {
                color: Some(wb.terminal_muted),
                font_size: Some(11.5),
                ..Style::empty()
            }));
        }
        if task.trace_logs.is_empty() {
            trace_lines.push(WidgetNode::text("—").with_style(Style {
                color: Some(wb.terminal_muted),
                font_size: Some(11.5),
                ..Style::empty()
            }));
        } else {
            for ev in task.trace_logs.iter().rev().take(12).rev() {
                trace_lines.push(WidgetNode::text(ev.line.clone()).with_style(Style {
                    color: Some(wb.terminal_fg),
                    font_size: Some(11.5),
                    ..Style::empty()
                }));
            }
        }
        let terminal = vstack(trace_lines, 3.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 3.0,
            })),
            padding: Some(Insets::all(10.0)),
            background_color: Some(wb.terminal_bg),
            corner_radius: Some(8.0),
            overflow_x: Some(Overflow::Clip),
            overflow_y: Some(Overflow::Auto),
            flex_grow: Some(1.0),
            ..Style::default()
        });

        let telemetry_col = vstack(
            vec![
                hstack(
                    vec![workers_card, speed_card, size_card],
                    8.0,
                    FlexAlign::Start,
                ),
                segment_bar_node(&task, st.ui.preset, s, 420.0),
                terminal,
            ],
            8.0,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            flex_grow: Some(1.0),
            overflow_x: Some(Overflow::Clip),
            overflow_y: Some(Overflow::Auto),
            ..Style::default()
        });

        let detail_col = inspector.render_embedded_column(&task);
        let body_split = WidgetNode::container(vec![telemetry_col, detail_col]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 10.0,
            })),
            flex_grow: Some(1.0),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        });

        vstack(
            vec![
                hstack(
                    vec![
                        title_text(task.filename.clone(), 15.0),
                        status_badge(
                            localize_status(st.ui.language, &task.status),
                            tokens.accent_primary,
                        ),
                    ],
                    8.0,
                    FlexAlign::SpaceBetween,
                ),
                divider(),
                body_split,
            ],
            8.0,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            flex_grow: Some(1.0),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        })
    } else {
        card(vec![body_text(s.table.empty_title)], 6.0)
    };

    hstack(vec![left_col, right_pane], 10.0, FlexAlign::Start).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Row,
            main_align: FlexAlign::Start,
            cross_align: FlexAlign::Stretch,
            gap: 10.0,
        })),
        flex_grow: Some(1.0),
        overflow: Some(Overflow::Clip),
        ..Style::default()
    })
}
