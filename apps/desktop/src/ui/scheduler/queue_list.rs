//! Left Queue List panel for SchedulerWorkbench displaying Download Queues & Sync Queues,
//! create-queue form, start/stop/sync-now controls, and queue deletion.

use std::sync::Arc;

use adm_desktop_core::helpers::scheduler::queue_task_counts;
use adm_ipc::{MessageBody, QueueType};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{NumberInput, Select, SelectOption, TextInput, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{
    card, danger_button, field_row, hstack, muted_text, nav_item, primary_button, status_badge,
    subtle_button, title_text, vstack,
};

#[derive(Clone)]
pub struct CreateQueueForm {
    pub open: Signal<bool>,
    pub name: Signal<TextEditor>,
    pub queue_type: Signal<String>,
    pub max_concurrent: Signal<f64>,
    pub sync_interval_mins: Signal<f64>,
}

impl CreateQueueForm {
    pub fn new() -> Self {
        Self {
            open: Signal::new(false),
            name: Signal::new(TextEditor::new()),
            queue_type: Signal::new("download".into()),
            max_concurrent: Signal::new(4.0),
            sync_interval_mins: Signal::new(60.0),
        }
    }
}

impl Default for CreateQueueForm {
    fn default() -> Self {
        Self::new()
    }
}

pub fn queue_list_node(ctx: &AppCtx, form: &CreateQueueForm) -> WidgetNode {
    let st = ctx.state.get();
    let sc = ctx.strings().scheduler;
    let tokens = current_theme_tokens();
    let selected_id = st
        .ui
        .selected_scheduler_queue_id
        .clone()
        .or_else(|| st.queues.first().map(|q| q.queue_id.clone()));

    let open_sig = form.open.clone();
    let mut items = vec![hstack(
        vec![
            title_text(sc.queues_heading, 13.5),
            primary_button(format!("+ {}", sc.new_queue_btn), move || {
                open_sig.set(!open_sig.get());
            }),
        ],
        6.0,
        FlexAlign::SpaceBetween,
    )];

    if form.open.get() {
        let type_opts = vec![
            SelectOption::new("download", sc.queue_type_download),
            SelectOption::new("sync", sc.queue_type_sync),
        ];
        let ipc_create = ctx.ipc.clone();
        let name_s = form.name.clone();
        let type_s = form.queue_type.clone();
        let max_s = form.max_concurrent.clone();
        let sync_s = form.sync_interval_mins.clone();
        let open_s = form.open.clone();
        let open_cancel = form.open.clone();

        let mut frows = vec![
            title_text(sc.new_queue_title, 12.5),
            field_row(
                sc.queue_name_label,
                WidgetNode::component(
                    TextInput::new(form.name.clone())
                        .placeholder(sc.queue_name_placeholder)
                        .clipboard(Arc::clone(&ctx.clipboard))
                        .width(210.0),
                ),
            ),
            field_row(
                sc.queue_type_label,
                WidgetNode::component(Select::new(type_opts, form.queue_type.clone()).width(210.0)),
            ),
            field_row(
                sc.max_concurrent_label,
                WidgetNode::component(
                    NumberInput::new(form.max_concurrent.clone(), 1.0, 32.0)
                        .step(1.0)
                        .precision(0),
                ),
            ),
        ];
        if form.queue_type.get() == "sync" {
            frows.push(field_row(
                sc.sync_interval_mins_label,
                WidgetNode::component(
                    NumberInput::new(form.sync_interval_mins.clone(), 5.0, 10080.0)
                        .step(5.0)
                        .precision(0),
                ),
            ));
        }
        frows.push(hstack(
            vec![
                subtle_button(ctx.strings().dialogs.cancel, move || open_cancel.set(false)),
                primary_button(sc.create_queue_confirm, move || {
                    let name = name_s.get().text.trim().to_string();
                    if name.is_empty() {
                        return;
                    }
                    let qtype = if type_s.get() == "sync" {
                        QueueType::Sync
                    } else {
                        QueueType::Download
                    };
                    ipc_create.send(MessageBody::CreateQueue {
                        name,
                        max_concurrent: Some(max_s.get().clamp(1.0, 32.0) as usize),
                        queue_type: qtype,
                        sync_interval_mins: (qtype == QueueType::Sync)
                            .then_some(sync_s.get().max(5.0) as u32),
                    });
                    ipc_create.send(MessageBody::ListQueues);
                    name_s.set(TextEditor::new());
                    open_s.set(false);
                }),
            ],
            6.0,
            FlexAlign::End,
        ));
        items.push(card(frows, 6.0));
    }

    for q in &st.queues {
        let is_sel = selected_id.as_deref() == Some(q.queue_id.as_str());
        let counts = queue_task_counts(&st, &q.queue_id);
        let (active_n, queued_n, total_n) = (counts.active, counts.queued, counts.total);
        let qid = q.queue_id.clone();
        let c_sel = ctx.clone();
        let badge_txt = match q.queue_type {
            QueueType::Sync => sc.queue_type_sync,
            QueueType::Download => sc.queue_type_download,
        };
        let state_badge = if q.running {
            status_badge(sc.status_running, tokens.status_success)
        } else {
            status_badge(sc.status_idle, tokens.text_muted)
        };

        let ipc_toggle = ctx.ipc.clone();
        let qid_toggle = q.queue_id.clone();
        let running = q.running;
        let toggle_label = if running {
            ctx.strings().sidebar.queue_stop
        } else {
            ctx.strings().sidebar.queue_start
        };

        let mut actions = vec![subtle_button(toggle_label, move || {
            if running {
                ipc_toggle.send(MessageBody::StopQueue {
                    queue_id: qid_toggle.clone(),
                });
            } else {
                ipc_toggle.send(MessageBody::StartQueue {
                    queue_id: qid_toggle.clone(),
                });
            }
            ipc_toggle.send(MessageBody::ListQueues);
        })];

        if q.queue_type == QueueType::Sync {
            let ipc_sync = ctx.ipc.clone();
            let qid_sync = q.queue_id.clone();
            actions.push(subtle_button(sc.sync_now_btn, move || {
                ipc_sync.send(MessageBody::TriggerSyncQueue {
                    queue_id: qid_sync.clone(),
                });
            }));
        }

        if q.queue_id != "main" {
            let ipc_del = ctx.ipc.clone();
            let qid_del = q.queue_id.clone();
            actions.push(danger_button(sc.delete_queue_btn, move || {
                ipc_del.send(MessageBody::DeleteQueue {
                    queue_id: qid_del.clone(),
                });
                ipc_del.send(MessageBody::ListQueues);
            }));
        }

        let scheduled_tag = if q.schedule.start_enabled || q.schedule.stop_enabled {
            format!(" · {}", ctx.strings().common.scheduled_tag)
        } else {
            String::new()
        };
        items.push(card(
            vec![
                nav_item(
                    format!("{} ({badge_txt}{scheduled_tag})", q.name),
                    is_sel,
                    move || {
                        c_sel
                            .update_state(|s| s.ui.selected_scheduler_queue_id = Some(qid.clone()));
                    },
                ),
                hstack(
                    vec![
                        state_badge,
                        muted_text(format!(
                            "{}: {active_n} · {}: {queued_n} · {}: {total_n}",
                            sc.active_count_label, sc.queued_count_label, sc.total_count_label
                        )),
                    ],
                    6.0,
                    FlexAlign::SpaceBetween,
                ),
                hstack(actions, 6.0, FlexAlign::Start),
            ],
            5.0,
        ));
    }

    vstack(items, 8.0).with_style(ironside_core::style::Style {
        width: Some(280.0),
        ..ironside_core::style::Style::default()
    })
}
