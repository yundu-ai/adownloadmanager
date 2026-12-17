use adm_ipc::{
    MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType, MAIN_QUEUE_ID,
};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::scheduler::helpers::{
    is_weekday_enabled, resolve_wake_timer_notice, toggle_weekday_bit,
};
use crate::i18n::tr;
use crate::icons::{
    IconAlertTriangle, IconCheckCircle, IconClock, IconPower, IconQueueDownload, IconQueueSync,
    IconRefresh,
};
use crate::state::DesktopState;

fn parse_completion_action(raw: &str) -> QueueCompletionAction {
    match raw {
        "exit_app" => QueueCompletionAction::ExitApp,
        "sleep" => QueueCompletionAction::Sleep,
        "shutdown" => QueueCompletionAction::Shutdown,
        _ => QueueCompletionAction::None,
    }
}

fn completion_action_value(action: QueueCompletionAction) -> &'static str {
    match action {
        QueueCompletionAction::None => "none",
        QueueCompletionAction::ExitApp => "exit_app",
        QueueCompletionAction::Sleep => "sleep",
        QueueCompletionAction::Shutdown => "shutdown",
    }
}

#[component]
pub fn ScheduleTab(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    queue: QueueDto,
) -> Element {
    let is_main = queue.queue_id == MAIN_QUEUE_ID;
    let is_sync = queue.queue_type == QueueType::Sync;

    let mut name = use_signal(|| queue.name.clone());
    let mut max_concurrent = use_signal(|| queue.max_concurrent.to_string());
    let mut start_enabled = use_signal(|| queue.schedule.start_enabled);
    let mut start_time = use_signal(|| {
        if queue.schedule.start_time.trim().is_empty() {
            "02:00".to_string()
        } else {
            queue.schedule.start_time.clone()
        }
    });
    let mut stop_enabled = use_signal(|| queue.schedule.stop_enabled);
    let mut stop_time = use_signal(|| {
        if queue.schedule.stop_time.trim().is_empty() {
            "07:00".to_string()
        } else {
            queue.schedule.stop_time.clone()
        }
    });
    let mut recurring = use_signal(|| queue.schedule.recurring);
    let mut days_mask = use_signal(|| queue.schedule.days_mask);
    let mut one_time_date = use_signal(|| queue.schedule.one_time_date.clone().unwrap_or_default());
    let mut start_on_startup = use_signal(|| queue.schedule.start_on_startup);
    let mut wake_from_sleep = use_signal(|| queue.schedule.wake_from_sleep);
    let mut retry_interval_secs = use_signal(|| queue.retry_interval_secs.to_string());
    let mut max_retries = use_signal(|| queue.max_retries.to_string());
    let mut sync_interval_mins = use_signal(|| queue.sync_interval_mins.to_string());
    let mut completion_command =
        use_signal(|| queue.completion_command.clone().unwrap_or_default());
    let mut completion_action = use_signal(|| queue.completion_action);
    let mut force_shutdown = use_signal(|| queue.force_shutdown);

    let snap = state.read();
    let lang = snap.ui.language;
    let wake_note = resolve_wake_timer_notice(&snap, lang);
    drop(snap);

    let sc = tr(lang).scheduler;
    let qid_sync = queue.queue_id.clone();
    let qid_save = queue.queue_id.clone();
    let fallback_concurrent = queue.max_concurrent;
    let fallback_retry_secs = queue.retry_interval_secs;
    let fallback_max_retries = queue.max_retries;
    let fallback_sync_mins = queue.sync_interval_mins;

    let ipc_sync = ipc.clone();
    let ipc_save = ipc.clone();
    let current_mask = *days_mask.read();
    let current_recurring = *recurring.read();
    let current_action = *completion_action.read();
    let current_force = *force_shutdown.read();

    let input_cls = "w-full min-w-0 h-8 px-2.5 rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed";
    let input_num_cls = "w-full min-w-0 h-8 px-2.5 rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num";
    let card_cls = "px-3.5 py-[13px] rounded-(--radius) border border-border bg-sidebar flex flex-col gap-2.5";

    rsx! {
        form {
            class: "flex flex-col gap-3",
            "data-testid": "scheduler-schedule-tab",
            onsubmit: move |evt| {
                evt.prevent_default();
                let trimmed_name = name.read().trim().to_string();
                let parsed_max = max_concurrent
                    .read()
                    .trim()
                    .parse::<usize>()
                    .unwrap_or(fallback_concurrent)
                    .clamp(1, 16);
                let parsed_retry_secs = retry_interval_secs
                    .read()
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(fallback_retry_secs);
                let parsed_max_retries = max_retries
                    .read()
                    .trim()
                    .parse::<u32>()
                    .unwrap_or(fallback_max_retries);
                let parsed_sync_mins = sync_interval_mins
                    .read()
                    .trim()
                    .parse::<u32>()
                    .unwrap_or(fallback_sync_mins)
                    .max(1);
                let is_rec = *recurring.read();
                let trimmed_date = one_time_date.read().trim().to_string();
                let sched = QueueScheduleDto {
                    start_enabled: *start_enabled.read(),
                    start_time: start_time.read().trim().to_string(),
                    stop_enabled: *stop_enabled.read(),
                    stop_time: stop_time.read().trim().to_string(),
                    recurring: is_rec,
                    days_mask: *days_mask.read(),
                    start_on_startup: *start_on_startup.read(),
                    one_time_date: (!is_rec && !trimmed_date.is_empty()).then_some(trimmed_date),
                    wake_from_sleep: *wake_from_sleep.read(),
                };
                ipc_save.send(MessageBody::ConfigureQueue {
                    queue_id: qid_save.clone(),
                    name: (!is_main && !trimmed_name.is_empty()).then_some(trimmed_name),
                    queue_type: None,
                    max_concurrent: Some(parsed_max),
                    sync_interval_mins: Some(parsed_sync_mins),
                    retry_interval_secs: Some(parsed_retry_secs),
                    max_retries: Some(parsed_max_retries),
                    schedule: Some(sched),
                    completion_action: Some(*completion_action.read()),
                    completion_command: Some(completion_command.read().trim().to_string()),
                    force_shutdown: Some(*force_shutdown.read()),
                });
                state.write().ui.transient_notice = Some(sc.config_saved_notice.to_string());
            },

            // Section 1: Basic Queue Settings
            div { class: "{card_cls}",
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        if is_sync {
                            IconQueueSync { size: 15 }
                        } else {
                            IconQueueDownload { size: 15 }
                        }
                        span { "{sc.schedule_section_basic}" }
                    }
                    span { class: if is_sync {
                            "text-[10px] px-[5px] py-px rounded-sm font-semibold bg-info-soft text-status-info"
                        } else {
                            "text-[10px] px-[5px] py-px rounded-sm font-semibold bg-accent-soft text-primary"
                        },
                        if is_sync { "{sc.queue_type_sync}" } else { "{sc.queue_type_download}" }
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-1.5 min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.queue_name_label}" }
                        input {
                            class: "{input_cls}",
                            r#type: "text",
                            disabled: is_main,
                            "data-testid": "input-queue-name",
                            value: "{name}",
                            oninput: move |evt| name.set(evt.value()),
                        }
                        if is_main {
                            span { class: "text-[11px] text-muted-foreground", "{sc.builtin_main_protected}" }
                        }
                    }
                    div { class: "flex flex-col gap-1.5 min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.max_concurrent_label}" }
                        input {
                            class: "{input_num_cls}",
                            r#type: "number",
                            min: "1",
                            max: "16",
                            "data-testid": "input-queue-max-concurrent",
                            value: "{max_concurrent}",
                            oninput: move |evt| max_concurrent.set(evt.value()),
                        }
                    }
                }
            }

            // Section 2: Timing & Recurrence
            div { class: "{card_cls}",
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconClock { size: 15 }
                        span { "{sc.schedule_section_timing}" }
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-1.5",
                        label { class: "inline-flex items-center gap-1.5 text-[12.5px] cursor-pointer",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-start-time-enabled",
                                checked: *start_enabled.read(),
                                onchange: move |evt| start_enabled.set(evt.checked()),
                            }
                            span { "{sc.start_time_enable}" }
                        }
                        input {
                            class: "{input_num_cls}",
                            r#type: "time",
                            disabled: !*start_enabled.read(),
                            "data-testid": "input-start-time",
                            value: "{start_time}",
                            oninput: move |evt| start_time.set(evt.value()),
                        }
                    }
                    div { class: "flex flex-col gap-1.5",
                        label { class: "inline-flex items-center gap-1.5 text-[12.5px] cursor-pointer",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-stop-time-enabled",
                                checked: *stop_enabled.read(),
                                onchange: move |evt| stop_enabled.set(evt.checked()),
                            }
                            span { "{sc.stop_time_enable}" }
                        }
                        input {
                            class: "{input_num_cls}",
                            r#type: "time",
                            disabled: !*stop_enabled.read(),
                            "data-testid": "input-stop-time",
                            value: "{stop_time}",
                            oninput: move |evt| stop_time.set(evt.value()),
                        }
                    }
                }

                div { class: "flex flex-col gap-1.5 min-w-0",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.recurrence_mode_label}" }
                    div { class: "flex flex-wrap gap-1.5",
                        button {
                            r#type: "button",
                            class: if current_recurring {
                                "h-7 px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors"
                            } else {
                                "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent"
                            },
                            "data-testid": "btn-mode-weekly",
                            onclick: move |_| recurring.set(true),
                            "{sc.recurrence_weekly}"
                        }
                        button {
                            r#type: "button",
                            class: if !current_recurring {
                                "h-7 px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors"
                            } else {
                                "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent"
                            },
                            "data-testid": "btn-mode-one-time",
                            onclick: move |_| recurring.set(false),
                            "{sc.recurrence_one_time}"
                        }
                    }
                }

                if current_recurring {
                    div { class: "flex flex-col gap-1.5 min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.weekdays_label}" }
                        div { class: "flex flex-wrap gap-1.5", "data-testid": "weekday-pills",
                            for (idx, day_label) in sc.weekday_short.iter().enumerate() {
                                {
                                    let active = is_weekday_enabled(current_mask, idx);
                                    rsx! {
                                        button {
                                            key: "wd-{idx}",
                                            r#type: "button",
                                            class: if active {
                                                "min-w-[38px] h-[30px] px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors"
                                            } else {
                                                "min-w-[38px] h-[30px] px-2.5 rounded-(--radius) border border-border bg-background text-muted-foreground text-xs font-semibold transition-colors hover:bg-accent hover:text-foreground"
                                            },
                                            "data-testid": "weekday-pill-{idx}",
                                            "data-active": if active { "true" } else { "false" },
                                            onclick: move |_| {
                                                let cur = *days_mask.read();
                                                days_mask.set(toggle_weekday_bit(cur, idx));
                                            },
                                            "{day_label}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    div { class: "flex flex-col gap-1.5 min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.one_time_date_label}" }
                        input {
                            class: "{input_num_cls}",
                            r#type: "date",
                            "data-testid": "input-one-time-date",
                            value: "{one_time_date}",
                            oninput: move |evt| one_time_date.set(evt.value()),
                        }
                    }
                }

                label { class: "inline-flex items-center gap-1.5 text-[12.5px] cursor-pointer",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-start-on-startup",
                        checked: *start_on_startup.read(),
                        onchange: move |evt| start_on_startup.set(evt.checked()),
                    }
                    span { "{sc.start_on_startup_label}" }
                }
            }

            // Section 3: Sync Queue Controls OR Download Queue Retry Policy
            if is_sync {
                div { class: "px-3.5 py-[13px] rounded-(--radius) border border-status-info/40 bg-info-soft/40 flex flex-col gap-2.5", "data-testid": "sync-queue-controls",
                    div { class: "flex items-center justify-between gap-2",
                        span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                            IconQueueSync { size: 15 }
                            span { "{sc.schedule_section_sync}" }
                        }
                        button {
                            r#type: "button",
                            class: "inline-flex items-center justify-center gap-1.5 h-7 px-2.5 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-xs font-semibold whitespace-nowrap transition-colors hover:bg-primary/90",
                            "data-testid": "btn-sync-now",
                            onclick: move |_| {
                                ipc_sync.send(MessageBody::TriggerSyncQueue { queue_id: qid_sync.clone() });
                                state.write().ui.transient_notice = Some(sc.sync_triggered_notice.to_string());
                            },
                            IconRefresh { size: 13 }
                            span { "{sc.sync_now_btn}" }
                        }
                    }
                    p { class: "text-[11px] text-muted-foreground", "{sc.sync_desc}" }
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex flex-col gap-1.5 min-w-0",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.sync_interval_mins_label}" }
                            input {
                                class: "{input_num_cls}",
                                r#type: "number",
                                min: "1",
                                "data-testid": "input-sync-interval",
                                value: "{sync_interval_mins}",
                                oninput: move |evt| sync_interval_mins.set(evt.value()),
                            }
                        }
                    }
                }
            } else {
                div { class: "{card_cls}", "data-testid": "retry-policy-section",
                    div { class: "flex items-center justify-between gap-2",
                        span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                            IconRefresh { size: 15 }
                            span { "{sc.schedule_section_retry}" }
                        }
                    }
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex flex-col gap-1.5 min-w-0",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.retry_interval_label}" }
                            input {
                                class: "{input_num_cls}",
                                r#type: "number",
                                min: "1",
                                "data-testid": "input-retry-interval",
                                value: "{retry_interval_secs}",
                                oninput: move |evt| retry_interval_secs.set(evt.value()),
                            }
                        }
                        div { class: "flex flex-col gap-1.5 min-w-0",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.max_retries_label}" }
                            input {
                                class: "{input_num_cls}",
                                r#type: "number",
                                min: "0",
                                max: "99",
                                "data-testid": "input-max-retries",
                                value: "{max_retries}",
                                oninput: move |evt| max_retries.set(evt.value()),
                            }
                        }
                    }
                    span { class: "text-[11px] text-muted-foreground", "{sc.max_retries_hint}" }
                }
            }

            // Section 4: Post-Queue Completion & Power Actions
            div { class: "{card_cls}",
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconPower { size: 15 }
                        span { "{sc.schedule_section_completion}" }
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-1.5 min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.completion_command_label}" }
                        input {
                            class: "{input_cls}",
                            r#type: "text",
                            "data-testid": "input-completion-command",
                            placeholder: "{sc.completion_command_placeholder}",
                            value: "{completion_command}",
                            oninput: move |evt| completion_command.set(evt.value()),
                        }
                    }
                    div { class: "flex flex-col gap-1.5 min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.completion_power_label}" }
                        select {
                            class: "{input_cls}",
                            "data-testid": "select-completion-action",
                            value: "{completion_action_value(current_action)}",
                            onchange: move |evt| {
                                completion_action.set(parse_completion_action(&evt.value()));
                            },
                            option { value: "none", "{sc.power_none}" }
                            option { value: "exit_app", "{sc.power_exit}" }
                            option { value: "sleep", "{sc.power_sleep}" }
                            option { value: "shutdown", "{sc.power_shutdown}" }
                        }
                    }
                }
                label { class: "inline-flex items-center gap-1.5 text-[12.5px] cursor-pointer",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-force-shutdown",
                        checked: current_force,
                        onchange: move |evt| force_shutdown.set(evt.checked()),
                    }
                    span { "{sc.force_shutdown_label}" }
                }
                if current_force || current_action == QueueCompletionAction::Shutdown {
                    div { class: "flex items-start gap-2 px-[11px] py-[9px] rounded-sm border border-status-danger/40 bg-danger-soft text-status-danger text-xs", "data-testid": "force-shutdown-warning",
                        IconAlertTriangle { size: 14 }
                        span { "{sc.force_shutdown_warning}" }
                    }
                }
                span { class: "text-[11px] text-muted-foreground", "{sc.power_safety_note}" }
            }

            // Section 5: Wake from Sleep Timer (Platform-Aware Notice)
            div { class: "{card_cls}",
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconClock { size: 15 }
                        span { "{sc.schedule_section_wake}" }
                    }
                }
                label { class: "inline-flex items-center gap-1.5 text-[12.5px] cursor-pointer",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-wake-from-sleep",
                        checked: *wake_from_sleep.read(),
                        onchange: move |evt| wake_from_sleep.set(evt.checked()),
                    }
                    span { "{sc.wake_from_sleep_label}" }
                }
                div { class: "px-[11px] py-[9px] rounded-sm border border-status-info/35 bg-info-soft text-foreground text-xs leading-relaxed", "data-testid": "wake-timer-notice",
                    "{wake_note}"
                }
            }

            // Save Action Footer
            div { class: "flex justify-end",
                button {
                    r#type: "submit",
                    class: "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:bg-primary/90",
                    "data-testid": "btn-save-queue-config",
                    IconCheckCircle { size: 14 }
                    span { "{sc.save_config_btn}" }
                }
            }
        }
    }
}
