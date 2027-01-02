//! Independent Download Complete OS child window with Open File, Reveal in Folder, Locate in
//! Main Window, and Close actions.

use adm_desktop_core::format::format_bytes;
use adm_desktop_core::window_types::{WindowHostCommand, WindowKey};
use adm_ipc::MessageBody;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, hstack, muted_text, primary_button, status_badge, subtle_button, title_text,
    vstack,
};

pub struct CompleteWindow {
    pub ctx: AppCtx,
    pub task_id: String,
}

impl CompleteWindow {
    pub fn new(ctx: AppCtx, task_id: String) -> Self {
        Self { ctx, task_id }
    }
}

impl Component for CompleteWindow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let s = self.ctx.strings();
        let w = s.windows;
        let tokens = current_theme_tokens();

        let Some(task) = st.tasks.get(&self.task_id).cloned() else {
            return card(vec![muted_text(w.complete_missing)], 8.0);
        };

        let size_str = format_bytes(task.total_bytes.unwrap_or(task.downloaded_bytes));
        let ipc_open = self.ctx.ipc.clone();
        let tid_open = self.task_id.clone();
        let ipc_rev = self.ctx.ipc.clone();
        let tid_rev = self.task_id.clone();
        let host_sel = self.ctx.host.clone();
        let tid_sel = self.task_id.clone();
        let host_close = self.ctx.host.clone();
        let tid_close = self.task_id.clone();

        vstack(
            vec![
                hstack(
                    vec![
                        title_text(w.complete_title, 15.0),
                        status_badge(size_str, tokens.status_success),
                    ],
                    8.0,
                    FlexAlign::SpaceBetween,
                ),
                muted_text(w.complete_subtitle),
                card(
                    vec![body_text(task.filename), muted_text(task.output_path)],
                    4.0,
                ),
                hstack(
                    vec![
                        primary_button(w.complete_open_file, move || {
                            ipc_open.send(MessageBody::OpenTaskFile {
                                task_id: tid_open.clone(),
                            });
                        }),
                        subtle_button(w.complete_reveal_folder, move || {
                            ipc_rev.send(MessageBody::RevealTaskInFolder {
                                task_id: tid_rev.clone(),
                            });
                        }),
                        subtle_button(w.drop_ctx_show_main, move || {
                            (host_sel.send_window_host_command)(
                                WindowHostCommand::SelectTaskInMain(tid_sel.clone()),
                            );
                            (host_sel.send_window_host_command)(WindowHostCommand::FocusMainWindow);
                        }),
                        subtle_button(s.dialogs.close, move || {
                            (host_close.close_child_window)(WindowKey::Complete(tid_close.clone()));
                        }),
                    ],
                    6.0,
                    FlexAlign::End,
                ),
            ],
            8.0,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            padding: Some(Insets::all(14.0)),
            background_color: Some(tokens.surface_canvas),
            ..Style::default()
        })
    }
}
