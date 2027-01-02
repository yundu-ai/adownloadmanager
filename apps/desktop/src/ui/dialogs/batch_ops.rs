//! Batch Save Directory, Delete Tasks, and Duplicate URL resolution modals.

use std::sync::Arc;

use adm_desktop_core::state::DuplicateUrlPending;
use adm_ipc::{DuplicateUrlAction, MessageBody};
use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Switch, TextInput};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, danger_button, field_row, hstack, modal_overlay, muted_text, primary_button,
    subtle_button,
};

#[derive(Clone)]
pub struct BatchSaveDirDialog {
    pub ctx: AppCtx,
    task_ids: Vec<String>,
    target_dir: Signal<TextEditor>,
}

impl BatchSaveDirDialog {
    pub fn new(ctx: AppCtx, task_ids: Vec<String>) -> Self {
        let default_dir = ctx.state.get().settings.download_dir.clone();
        Self {
            ctx,
            task_ids,
            target_dir: Signal::new(TextEditor::with_text(default_dir)),
        }
    }
}

impl Component for BatchSaveDirDialog {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let c_esc = self.ctx.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                c_esc.update_state(|st| st.close_dialog());
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });
        let d = self.ctx.strings().dialogs;
        let host_pick = self.ctx.host.clone();
        let dir_pick = self.target_dir.clone();
        let title = d.batch_save_dir_title;
        let ctx_ok = self.ctx.clone();
        let ids_ok = self.task_ids.clone();
        let dir_ok = self.target_dir.clone();
        let ctx_cancel = self.ctx.clone();

        modal_overlay(
            d.batch_save_dir_title,
            460.0,
            vec![
                muted_text(format!(
                    "{} ({})",
                    d.batch_save_dir_desc,
                    self.task_ids.len()
                )),
                field_row(
                    d.save_dir_label,
                    hstack(
                        vec![
                            WidgetNode::component(
                                TextInput::new(self.target_dir.clone())
                                    .clipboard(Arc::clone(&self.ctx.clipboard))
                                    .width(340.0),
                            ),
                            subtle_button(d.browse, move || {
                                if let Some(dir) = (host_pick.pick_folder)(title) {
                                    dir_pick.set(TextEditor::with_text(dir));
                                }
                            }),
                        ],
                        6.0,
                        FlexAlign::Start,
                    ),
                ),
                hstack(
                    vec![
                        subtle_button(d.cancel, move || {
                            ctx_cancel.update_state(|st| st.close_dialog());
                        }),
                        primary_button(d.batch_save_dir_confirm, move || {
                            let target = dir_ok.get().text.trim().to_string();
                            if !target.is_empty() && !ids_ok.is_empty() {
                                ctx_ok.ipc.send_and_refresh_tasks(
                                    MessageBody::BatchChangeSaveDir {
                                        task_ids: ids_ok.clone(),
                                        target_dir: target,
                                    },
                                );
                                ctx_ok.update_state(|st| st.close_dialog());
                            }
                        }),
                    ],
                    8.0,
                    FlexAlign::End,
                ),
            ],
        )
    }
}

#[derive(Clone)]
pub struct DeleteTasksDialog {
    pub ctx: AppCtx,
    task_ids: Vec<String>,
    delete_files: Signal<bool>,
}

impl DeleteTasksDialog {
    pub fn new(ctx: AppCtx, task_ids: Vec<String>) -> Self {
        Self {
            ctx,
            task_ids,
            delete_files: Signal::new(false),
        }
    }
}

impl Component for DeleteTasksDialog {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let c_esc = self.ctx.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                c_esc.update_state(|st| st.close_dialog());
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });
        let d = self.ctx.strings().dialogs;
        let ctx_del = self.ctx.clone();
        let ids_del = self.task_ids.clone();
        let del_files = self.delete_files.clone();
        let ctx_cancel = self.ctx.clone();

        modal_overlay(
            d.delete_title,
            420.0,
            vec![
                body_text(format!("{} {}", d.delete_desc_prefix, self.task_ids.len())),
                WidgetNode::component(Switch::new(
                    d.delete_files_checkbox,
                    self.delete_files.clone(),
                )),
                hstack(
                    vec![
                        subtle_button(d.cancel, move || {
                            ctx_cancel.update_state(|st| st.close_dialog());
                        }),
                        danger_button(d.delete_confirm_btn, move || {
                            let with_file = del_files.get();
                            for id in &ids_del {
                                ctx_del.ipc.send(MessageBody::DeleteTask {
                                    task_id: id.clone(),
                                    delete_file: with_file,
                                });
                            }
                            ctx_del.ipc.send(MessageBody::ListTasks);
                            ctx_del.update_state(|st| {
                                st.selected_ids.retain(|id| !ids_del.contains(id));
                                st.close_dialog();
                            });
                        }),
                    ],
                    8.0,
                    FlexAlign::End,
                ),
            ],
        )
    }
}

#[derive(Clone)]
pub struct DuplicateUrlModal {
    pub ctx: AppCtx,
    pub pending: DuplicateUrlPending,
}

impl DuplicateUrlModal {
    pub fn new(ctx: AppCtx, pending: DuplicateUrlPending) -> Self {
        Self { ctx, pending }
    }
}

impl Component for DuplicateUrlModal {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let c_esc = self.ctx.clone();
        let pid_esc = self.pending.pending_id.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                c_esc.ipc.send(MessageBody::ResolveDuplicateUrl {
                    pending_id: pid_esc.clone(),
                    action: DuplicateUrlAction::Cancel,
                });
                c_esc.update_state(|st| {
                    st.pending_duplicates.retain(|d| d.pending_id != pid_esc);
                });
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let d = self.ctx.strings().dialogs;
        let p = &self.pending;
        let send_action = |action: DuplicateUrlAction| {
            let c = self.ctx.clone();
            let pid = p.pending_id.clone();
            let existing = p.existing_task_id.clone();
            move || {
                c.ipc.send(MessageBody::ResolveDuplicateUrl {
                    pending_id: pid.clone(),
                    action,
                });
                c.update_state(|st| {
                    st.pending_duplicates.retain(|x| x.pending_id != pid);
                    if action == DuplicateUrlAction::OpenExisting {
                        st.select_single(&existing);
                    }
                });
            }
        };

        modal_overlay(
            d.duplicate_title,
            480.0,
            vec![
                muted_text(d.duplicate_desc),
                body_text(format!(
                    "{}: {} ({})",
                    d.duplicate_existing_label, p.existing_filename, p.existing_status
                )),
                muted_text(format!(
                    "{}: {}",
                    d.duplicate_suggested_label, p.suggested_filename
                )),
                hstack(
                    vec![
                        subtle_button(d.cancel, send_action(DuplicateUrlAction::Cancel)),
                        subtle_button(
                            d.duplicate_open_existing,
                            send_action(DuplicateUrlAction::OpenExisting),
                        ),
                        subtle_button(
                            d.duplicate_overwrite,
                            send_action(DuplicateUrlAction::OverwriteExisting),
                        ),
                        primary_button(
                            d.duplicate_as_new,
                            send_action(DuplicateUrlAction::DownloadAsNew),
                        ),
                    ],
                    6.0,
                    FlexAlign::End,
                ),
            ],
        )
    }
}
