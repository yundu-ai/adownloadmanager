//! Independent Task Progress OS child window supporting `start_minimized` preference, live
//! title formatting, proportional `Segment` bar, pause/resume/cancel, and expandable connections.

use adm_desktop_core::format::{format_bytes, format_eta, format_percent, format_speed};
use adm_desktop_core::i18n::{Language, localize_status, tr};
use adm_desktop_core::state::is_live_recording_task;
use adm_desktop_core::window_types::{WindowHostCommand, WindowKey};
use adm_ipc::{MessageBody, TaskStatusDto, is_active_task_status};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_reactivity::Signal;
use ironside_widget::{ProgressBar, Switch, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::inspector::connection_table::connection_table_node;
use crate::ui::inspector::segment_bar::segment_bar_node;
use crate::ui::kit::{
    body_text, card, danger_button, hstack, muted_text, primary_button, status_badge,
    subtle_button, title_text, vstack,
};

pub fn format_progress_window_title(task: Option<&TaskStatusDto>, lang: Language) -> String {
    let w = tr(lang).windows;
    let Some(t) = task else {
        return w.progress_title.to_string();
    };
    let pct = format_percent(t.downloaded_bytes, t.total_bytes, &t.status);
    if t.speed_bps > 0 {
        format!("{pct} {} — {}", format_speed(t.speed_bps), t.filename)
    } else {
        format!("{pct} — {}", t.filename)
    }
}

pub struct ProgressWindow {
    pub ctx: AppCtx,
    pub task_id: String,
    show_connections: Signal<bool>,
}

impl ProgressWindow {
    pub fn new(ctx: AppCtx, task_id: String) -> Self {
        Self {
            ctx,
            task_id,
            show_connections: Signal::new(false),
        }
    }
}

impl Component for ProgressWindow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let s = self.ctx.strings();
        let w = s.windows;
        let tokens = current_theme_tokens();

        let Some(task) = st.tasks.get(&self.task_id).cloned() else {
            return card(vec![muted_text(w.progress_missing)], 8.0);
        };

        let ratio = task
            .total_bytes
            .filter(|&t| t > 0)
            .map(|t| (task.downloaded_bytes as f32 / t as f32).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let pct = format_percent(task.downloaded_bytes, task.total_bytes, &task.status);
        let eta = task
            .total_bytes
            .map(|t| format_eta(t.saturating_sub(task.downloaded_bytes), task.speed_bps))
            .unwrap_or_else(|| "—".into());
        let is_active = is_active_task_status(&task.status);
        let is_live = is_live_recording_task(&task);

        let min_sig = Signal::new(st.prefs.progress_start_minimized);
        let host_min = self.ctx.host.clone();
        let show_conn = self.show_connections.get();
        let sc_sig = self.show_connections.clone();

        let mut action_btns = Vec::new();
        if is_live && is_active {
            let ipc = self.ctx.ipc.clone();
            let tid = self.task_id.clone();
            action_btns.push(danger_button(s.inspector.stop_and_save, move || {
                ipc.send_and_refresh_tasks(MessageBody::StopLiveRecording {
                    task_id: tid.clone(),
                });
            }));
        } else if is_active {
            let ipc = self.ctx.ipc.clone();
            let tid = self.task_id.clone();
            action_btns.push(subtle_button(w.progress_pause_btn, move || {
                ipc.send_and_refresh_tasks(MessageBody::CancelTask {
                    task_id: tid.clone(),
                });
            }));
        } else {
            let ipc = self.ctx.ipc.clone();
            let tid = self.task_id.clone();
            action_btns.push(primary_button(w.progress_resume_btn, move || {
                ipc.send_and_refresh_tasks(MessageBody::ResumeTask {
                    task_id: tid.clone(),
                });
            }));
        }
        let host_close = self.ctx.host.clone();
        let tid_close = self.task_id.clone();
        action_btns.push(subtle_button(s.dialogs.close, move || {
            (host_close.close_child_window)(WindowKey::Progress(tid_close.clone()));
        }));

        let mut rows = vec![
            hstack(
                vec![
                    title_text(task.filename.clone(), 14.0),
                    status_badge(
                        localize_status(st.ui.language, &task.status),
                        tokens.accent_primary,
                    ),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            WidgetNode::component(ProgressBar::determinate(ratio).width(440.0).height(8.0)),
            hstack(
                vec![
                    body_text(format!(
                        "{}: {}",
                        w.progress_speed_label,
                        format_speed(task.speed_bps)
                    )),
                    body_text(pct),
                    muted_text(format!(
                        "{}: {} / {} · {}: {eta}",
                        w.progress_size_label,
                        format_bytes(task.downloaded_bytes),
                        task.total_bytes
                            .map(format_bytes)
                            .unwrap_or_else(|| "?".into()),
                        w.progress_eta_label
                    )),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            segment_bar_node(&task, st.ui.preset, s, 440.0),
            hstack(
                vec![
                    WidgetNode::component(
                        Switch::new(w.progress_start_minimized, min_sig).on_change(move |v| {
                            (host_min.send_window_host_command)(
                                WindowHostCommand::SetProgressStartMinimized(v),
                            );
                        }),
                    ),
                    subtle_button(
                        if show_conn {
                            w.progress_hide_connections
                        } else {
                            w.progress_show_connections
                        },
                        move || sc_sig.set(!sc_sig.get()),
                    ),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            hstack(action_btns, 8.0, FlexAlign::End),
        ];

        if show_conn {
            rows.push(connection_table_node(&task, s));
        }

        vstack(rows, 8.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            padding: Some(Insets::all(14.0)),
            overflow_x: Some(Overflow::Clip),
            overflow_y: Some(Overflow::Auto),
            background_color: Some(tokens.surface_canvas),
            ..Style::default()
        })
    }
}
