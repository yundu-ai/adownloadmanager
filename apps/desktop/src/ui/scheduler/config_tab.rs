//! Queue Schedule & Automation tab: concurrency, start/stop time window, weekday bitmask,
//! Sync Queue interval, retry policy, completion command & power action (`ConfigureQueue`).

use std::sync::Arc;

use adm_desktop_core::helpers::scheduler::{is_weekday_enabled, toggle_weekday_bit};
use adm_ipc::{MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{NumberInput, Select, SelectOption, Switch, TextInput};

use crate::context::AppCtx;
use crate::ui::kit::{
    card, field_row, hstack, muted_text, nav_item, primary_button, title_text, vstack,
};

#[derive(Clone)]
pub struct ScheduleDraft {
    pub tracked_queue_id: Signal<String>,
    pub name: Signal<TextEditor>,
    pub max_concurrent: Signal<f64>,
    pub sync_interval_mins: Signal<f64>,
    pub retry_interval_secs: Signal<f64>,
    pub max_retries: Signal<f64>,
    pub start_time: Signal<TextEditor>,
    pub stop_time: Signal<TextEditor>,
    pub days_mask: Signal<u8>,
    pub start_on_startup: Signal<bool>,
    pub wake_from_sleep: Signal<bool>,
    pub completion_action: Signal<String>,
    pub completion_command: Signal<TextEditor>,
    pub force_shutdown: Signal<bool>,
}

impl ScheduleDraft {
    pub fn new() -> Self {
        Self {
            tracked_queue_id: Signal::new(String::new()),
            name: Signal::new(TextEditor::new()),
            max_concurrent: Signal::new(4.0),
            sync_interval_mins: Signal::new(60.0),
            retry_interval_secs: Signal::new(30.0),
            max_retries: Signal::new(5.0),
            start_time: Signal::new(TextEditor::new()),
            stop_time: Signal::new(TextEditor::new()),
            days_mask: Signal::new(0x7f),
            start_on_startup: Signal::new(false),
            wake_from_sleep: Signal::new(false),
            completion_action: Signal::new("none".into()),
            completion_command: Signal::new(TextEditor::new()),
            force_shutdown: Signal::new(false),
        }
    }

    pub fn sync_from(&self, q: &QueueDto) {
        if self.tracked_queue_id.get() == q.queue_id {
            return;
        }
        self.tracked_queue_id.set(q.queue_id.clone());
        self.name.set(TextEditor::with_text(q.name.clone()));
        self.max_concurrent.set(q.max_concurrent as f64);
        self.sync_interval_mins.set(q.sync_interval_mins as f64);
        self.retry_interval_secs.set(q.retry_interval_secs as f64);
        self.max_retries.set(q.max_retries as f64);
        self.start_time
            .set(TextEditor::with_text(q.schedule.start_time.clone()));
        self.stop_time
            .set(TextEditor::with_text(q.schedule.stop_time.clone()));
        self.days_mask.set(q.schedule.days_mask);
        self.start_on_startup.set(q.schedule.start_on_startup);
        self.wake_from_sleep.set(q.schedule.wake_from_sleep);
        self.completion_action.set(
            match q.completion_action {
                QueueCompletionAction::None => "none",
                QueueCompletionAction::ExitApp => "exit_app",
                QueueCompletionAction::Sleep => "sleep",
                QueueCompletionAction::Shutdown => "shutdown",
            }
            .into(),
        );
        self.completion_command.set(TextEditor::with_text(
            q.completion_command.clone().unwrap_or_default(),
        ));
        self.force_shutdown.set(q.force_shutdown);
    }
}

impl Default for ScheduleDraft {
    fn default() -> Self {
        Self::new()
    }
}

pub fn schedule_tab_node(ctx: &AppCtx, queue: &QueueDto, draft: &ScheduleDraft) -> WidgetNode {
    draft.sync_from(queue);
    let sc = ctx.strings().scheduler;

    let mask = draft.days_mask.get();
    let mut day_btns = Vec::new();
    for (day, label) in sc.weekday_short.iter().enumerate() {
        let active = is_weekday_enabled(mask, day);
        let mask_sig = draft.days_mask.clone();
        day_btns.push(nav_item(*label, active, move || {
            mask_sig.set(toggle_weekday_bit(mask_sig.get(), day));
        }));
    }

    let power_opts = vec![
        SelectOption::new("none", sc.power_none),
        SelectOption::new("exit_app", sc.power_exit),
        SelectOption::new("sleep", sc.power_sleep),
        SelectOption::new("shutdown", sc.power_shutdown),
    ];

    let mut sections = vec![
        card(
            vec![
                title_text(sc.schedule_section_basic, 13.0),
                hstack(
                    vec![
                        field_row(
                            sc.queue_name_label,
                            WidgetNode::component(
                                TextInput::new(draft.name.clone())
                                    .clipboard(Arc::clone(&ctx.clipboard))
                                    .width(220.0),
                            ),
                        ),
                        field_row(
                            sc.max_concurrent_label,
                            WidgetNode::component(
                                NumberInput::new(draft.max_concurrent.clone(), 1.0, 32.0)
                                    .step(1.0)
                                    .precision(0),
                            ),
                        ),
                    ],
                    12.0,
                    FlexAlign::Start,
                ),
            ],
            8.0,
        ),
        card(
            vec![
                title_text(sc.schedule_section_timing, 13.0),
                hstack(
                    vec![
                        field_row(
                            sc.start_time_enable,
                            WidgetNode::component(
                                TextInput::new(draft.start_time.clone())
                                    .placeholder("HH:MM")
                                    .clipboard(Arc::clone(&ctx.clipboard))
                                    .width(120.0),
                            ),
                        ),
                        field_row(
                            sc.stop_time_enable,
                            WidgetNode::component(
                                TextInput::new(draft.stop_time.clone())
                                    .placeholder("HH:MM")
                                    .clipboard(Arc::clone(&ctx.clipboard))
                                    .width(120.0),
                            ),
                        ),
                    ],
                    12.0,
                    FlexAlign::Start,
                ),
                field_row(sc.weekdays_label, hstack(day_btns, 4.0, FlexAlign::Start)),
                hstack(
                    vec![
                        WidgetNode::component(Switch::new(
                            sc.start_on_startup_label,
                            draft.start_on_startup.clone(),
                        )),
                        WidgetNode::component(Switch::new(
                            sc.wake_from_sleep_label,
                            draft.wake_from_sleep.clone(),
                        )),
                    ],
                    12.0,
                    FlexAlign::Start,
                ),
            ],
            8.0,
        ),
    ];

    sections.push(card(
        vec![
            title_text(sc.schedule_section_retry, 13.0),
            hstack(
                vec![
                    field_row(
                        sc.retry_interval_label,
                        WidgetNode::component(
                            NumberInput::new(draft.retry_interval_secs.clone(), 1.0, 3600.0)
                                .step(5.0)
                                .precision(0),
                        ),
                    ),
                    field_row(
                        sc.max_retries_label,
                        WidgetNode::component(
                            NumberInput::new(draft.max_retries.clone(), 0.0, 100.0)
                                .step(1.0)
                                .precision(0),
                        ),
                    ),
                ],
                12.0,
                FlexAlign::Start,
            ),
        ],
        6.0,
    ));

    if queue.queue_type == QueueType::Sync {
        sections.push(card(
            vec![
                title_text(sc.schedule_section_sync, 13.0),
                muted_text(sc.sync_desc),
                field_row(
                    sc.sync_interval_mins_label,
                    WidgetNode::component(
                        NumberInput::new(draft.sync_interval_mins.clone(), 5.0, 10080.0)
                            .step(5.0)
                            .precision(0),
                    ),
                ),
            ],
            6.0,
        ));
    }

    sections.push(card(
        vec![
            title_text(sc.schedule_section_completion, 13.0),
            hstack(
                vec![
                    field_row(
                        sc.completion_power_label,
                        WidgetNode::component(
                            Select::new(power_opts, draft.completion_action.clone()).width(180.0),
                        ),
                    ),
                    field_row(
                        sc.completion_command_label,
                        WidgetNode::component(
                            TextInput::new(draft.completion_command.clone())
                                .placeholder(sc.completion_command_placeholder)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(260.0),
                        ),
                    ),
                ],
                10.0,
                FlexAlign::Start,
            ),
            WidgetNode::component(Switch::new(
                sc.force_shutdown_label,
                draft.force_shutdown.clone(),
            )),
        ],
        8.0,
    ));

    let ctx_save = ctx.clone();
    let qid = queue.queue_id.clone();
    let qtype = queue.queue_type;
    let d_save = draft.clone();
    let notice = sc.config_saved_notice.to_string();
    sections.push(hstack(
        vec![primary_button(sc.save_config_btn, move || {
            let action = match d_save.completion_action.get().as_str() {
                "exit_app" => QueueCompletionAction::ExitApp,
                "sleep" => QueueCompletionAction::Sleep,
                "shutdown" => QueueCompletionAction::Shutdown,
                _ => QueueCompletionAction::None,
            };
            let st_txt = d_save.start_time.get().text.trim().to_string();
            let sp_txt = d_save.stop_time.get().text.trim().to_string();
            let cmd_txt = d_save.completion_command.get().text.trim().to_string();
            ctx_save.ipc.send(MessageBody::ConfigureQueue {
                queue_id: qid.clone(),
                name: Some(d_save.name.get().text.trim().to_string()),
                queue_type: Some(qtype),
                max_concurrent: Some(d_save.max_concurrent.get().clamp(1.0, 32.0) as usize),
                sync_interval_mins: Some(d_save.sync_interval_mins.get().max(5.0) as u32),
                retry_interval_secs: Some(d_save.retry_interval_secs.get().max(1.0) as u64),
                max_retries: Some(d_save.max_retries.get().max(0.0) as u32),
                schedule: Some(QueueScheduleDto {
                    start_enabled: !st_txt.is_empty(),
                    start_time: st_txt,
                    stop_enabled: !sp_txt.is_empty(),
                    stop_time: sp_txt,
                    recurring: true,
                    days_mask: d_save.days_mask.get(),
                    one_time_date: None,
                    start_on_startup: d_save.start_on_startup.get(),
                    wake_from_sleep: d_save.wake_from_sleep.get(),
                }),
                completion_action: Some(action),
                completion_command: (!cmd_txt.is_empty()).then_some(cmd_txt),
                force_shutdown: Some(d_save.force_shutdown.get()),
            });
            ctx_save.ipc.send(MessageBody::ListQueues);
            ctx_save.update_state(|s| s.ui.transient_notice = Some(notice.clone()));
        })],
        8.0,
        FlexAlign::End,
    ));

    vstack(sections, 10.0)
}
