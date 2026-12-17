use adm_ipc::{is_active_task_status, MessageBody, TaskCompletionAction, TaskStatusDto};
use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;

use crate::components::inspector::connection_table::render_connection_table;
use crate::components::inspector::segment_bar::render_segment_bar;
use crate::format::{
    display_host, format_bytes, format_duration, format_eta, format_percent, format_progress_ratio,
    format_speed,
};
use crate::i18n::{localize_status, tr, Language};
use crate::icons::{
    IconChevronDown, IconChevronUp, IconFolder, IconFolderOpen, IconPause, IconPin, IconPlay,
    IconRadio, IconStop, IconX,
};
use crate::state::{is_completed_status, is_live_recording_task};
use crate::windows::{
    use_child_window_state, WindowBridge, WindowHostCommand, WindowKey, WindowShell,
};

/// Build dynamic native window title (`{pct} — {filename}` or `LIVE — {filename}`).
pub fn format_progress_window_title(task: &TaskStatusDto, lang: Language) -> String {
    if is_live_recording_task(task) {
        return format!("LIVE — {}", task.filename);
    }
    let pct = format_percent(task.downloaded_bytes, task.total_bytes, &task.status);
    if pct != "—" {
        format!("{pct} — {}", task.filename)
    } else {
        format!(
            "{} — {}",
            localize_status(lang, &task.status),
            task.filename
        )
    }
}

#[component]
pub fn ProgressWindow(bridge: WindowBridge, task_id: String) -> Element {
    let state = use_child_window_state(&bridge, WindowKey::Progress(task_id.clone()));
    let desktop_opt = use_hook(try_consume_context::<DesktopContext>);
    let ipc = bridge.ipc();

    let mut pinned = use_signal(|| false);
    let mut show_connections = use_signal(|| false);
    let mut limit_initialized = use_signal(|| false);
    let mut limit_enabled = use_signal(|| false);
    let mut limit_kbps_input = use_signal(|| "512".to_string());

    // Sync native OS window title whenever progress or task state updates.
    let desktop_title = desktop_opt.clone();
    let tid_title = task_id.clone();
    use_effect(move || {
        let snap = state.read();
        let lang = snap.ui.language;
        let title = snap
            .tasks
            .get(&tid_title)
            .map(|t| format_progress_window_title(t, lang))
            .unwrap_or_else(|| tr(lang).windows.progress_title.to_string());
        drop(snap);
        if let Some(ref desktop) = desktop_title {
            desktop.set_title(&title);
        }
    });

    let snap = state.read();
    let lang = snap.ui.language;
    let task_opt = snap.tasks.get(&task_id).cloned();
    let start_minimized_pref = snap.prefs.progress_start_minimized;
    drop(snap);

    let s = tr(lang);
    let w = s.windows;
    let insp = s.inspector;

    let Some(task) = task_opt else {
        let desktop_close = desktop_opt.clone();
        return rsx! {
            WindowShell { state, testid: "window-progress",
                div { class: "flex flex-1 flex-col items-center justify-center gap-2.5 p-5 text-center text-muted-foreground",
                    p { "{w.progress_missing}" }
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent",
                        onclick: move |_| {
                            if let Some(ref desktop) = desktop_close {
                                desktop.close();
                            }
                        },
                        "{s.dialogs.close}"
                    }
                }
            }
        };
    };

    if !*limit_initialized.read() {
        limit_initialized.set(true);
        if let Some(bps) = task.speed_limit_bps.filter(|&v| v > 0) {
            limit_enabled.set(true);
            limit_kbps_input.set(((bps / 1024).max(1)).to_string());
        }
    }

    let is_active = is_active_task_status(&task.status);
    let is_completed = is_completed_status(&task.status);
    let is_live = is_live_recording_task(&task);
    let host = display_host(&task.url);
    let status_label = localize_status(lang, &task.status);
    let pct_text = format_percent(task.downloaded_bytes, task.total_bytes, &task.status);
    let ratio = format_progress_ratio(task.downloaded_bytes, task.total_bytes, &task.status);
    let bar_width = format!("{:.2}%", ratio * 100.0);
    let total_str = task
        .total_bytes
        .map(format_bytes)
        .unwrap_or_else(|| "?".to_string());
    let eta_text = if is_live && is_active {
        format_duration(task.recorded_duration_secs)
    } else if is_active {
        match task.total_bytes {
            Some(total) => format_eta(total.saturating_sub(task.downloaded_bytes), task.speed_bps),
            None => "—".to_string(),
        }
    } else {
        "—".to_string()
    };
    let resumable_label = if task.total_splits > 1 || task.segments.len() > 1 {
        w.progress_resumable_multi
    } else {
        w.progress_resumable_single
    };
    let completion_val = completion_action_to_str(task.completion_action);

    let desktop_pin = desktop_opt.clone();
    let desktop_close = desktop_opt.clone();
    let bridge_min = bridge.clone();
    let tid_stop_live = task.task_id.clone();
    let tid_lim_tog = task.task_id.clone();
    let tid_lim_apply = task.task_id.clone();
    let tid_comp = task.task_id.clone();
    let tid_pause = task.task_id.clone();
    let tid_resume = task.task_id.clone();
    let tid_cancel = task.task_id.clone();
    let tid_open = task.task_id.clone();
    let tid_reveal = task.task_id.clone();

    let ipc_stop_live = ipc.clone();
    let ipc_lim_tog = ipc.clone();
    let ipc_lim_apply = ipc.clone();
    let ipc_comp = ipc.clone();
    let ipc_pause = ipc.clone();
    let ipc_resume = ipc.clone();
    let ipc_cancel = ipc.clone();
    let ipc_open = ipc.clone();
    let ipc_reveal = ipc.clone();

    rsx! {
        WindowShell { state, testid: "window-progress",
            header { class: "flex shrink-0 items-center justify-between gap-2.5 border-b border-border bg-sidebar px-3.5 py-3",
                div { class: "flex min-w-0 flex-1 flex-col gap-1",
                    h2 { class: "m-0 flex min-w-0 items-center gap-[7px] text-[14px] font-semibold",
                        span { class: "truncate", title: "{task.filename}", "{task.filename}" }
                        if is_live {
                            span { class: "inline-flex shrink-0 items-center gap-[3px] rounded bg-danger-soft px-[5px] py-px text-[10px] font-bold tracking-[0.02em] text-status-danger", "{s.table.live_badge}" }
                        }
                    }
                    div { class: "flex flex-wrap items-center gap-1.5 text-[11.5px] text-muted-foreground",
                        span { class: "inline-flex h-[22px] items-center gap-[5px] rounded-full bg-accent-soft px-2 text-[11.5px] font-semibold text-status-success", "{status_label}" }
                        span { class: "inline-flex items-center gap-1 rounded bg-muted px-[7px] py-px text-[11px] font-medium text-muted-foreground", "{resumable_label}" }
                        if !host.is_empty() {
                            span { "{host}" }
                        }
                    }
                }
                button {
                    class: if *pinned.read() {
                        "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary bg-accent-soft px-2.5 text-[12px] font-medium text-primary transition-colors hover:bg-accent"
                    } else {
                        "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12px] font-medium text-foreground transition-colors hover:bg-accent"
                    },
                    "data-testid": "btn-progress-pin",
                    onclick: move |_| {
                        let next = !*pinned.read();
                        pinned.set(next);
                        if let Some(ref desktop) = desktop_pin {
                            desktop.set_always_on_top(next);
                        }
                    },
                    IconPin { size: 13 }
                    span { "{w.progress_pin_on_top}" }
                }
            }

            div { class: "flex min-h-0 flex-1 flex-col gap-2.5 overflow-y-auto px-3.5 py-3",
                // Live Recording Control Banner
                if is_live {
                    section { class: "flex flex-col gap-2 rounded-md border border-status-danger/40 bg-danger-soft px-[11px] py-2.5", "data-testid": "progress-live-recording",
                        div { class: "flex items-center gap-1.5 text-[12.5px]",
                            span { class: "h-2 w-2 shrink-0 rounded-full bg-status-danger" }
                            IconRadio { size: 14 }
                            strong { "{insp.live_recording_title}" }
                        }
                        div { class: "flex flex-wrap gap-2.5 text-[11.5px] text-foreground num",
                            span { "{insp.live_elapsed}: {format_duration(task.recorded_duration_secs)}" }
                            span { "{insp.live_recorded}: {format_bytes(task.downloaded_bytes)}" }
                            span { "{format_speed(task.speed_bps)}" }
                        }
                        button {
                            class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-status-danger/80 bg-status-danger px-2.5 text-[12px] font-semibold text-white transition-colors hover:bg-status-danger/90",
                            "data-testid": "btn-progress-stop-live",
                            onclick: move |_| {
                                ipc_stop_live.send_and_refresh_tasks(
                                    MessageBody::StopLiveRecording {
                                        task_id: tid_stop_live.clone(),
                                    },
                                );
                            },
                            IconStop { size: 13 }
                            span { "{insp.stop_and_save}" }
                        }
                    }
                }

                // Total Progress Hero & Core Telemetry
                section { class: "flex flex-col gap-2 rounded-md border border-border bg-card px-3 py-2.5", "data-testid": "progress-hero",
                    div { class: "flex flex-wrap items-center justify-between gap-2.5",
                        span { class: "inline-flex items-center gap-[5px] text-[12px] font-semibold text-foreground", "{w.progress_title}" }
                        span { class: "num", "data-testid": "progress-pct", "{pct_text}" }
                    }
                    div { class: "relative h-2.5 overflow-hidden rounded-full bg-muted",
                        div { class: "relative h-full overflow-hidden rounded-full bg-primary transition-[width] duration-150", style: "width: {bar_width};",
                            if is_active {
                                div { class: "pointer-events-none absolute inset-0 w-1/2 bg-linear-to-r from-transparent via-white/38 to-transparent adm-segment-shimmer" }
                            }
                        }
                    }
                    div { class: "grid grid-cols-3 gap-2",
                        div { class: "flex flex-col gap-0.5 rounded border border-border bg-sidebar px-2 py-1.5",
                            span { class: "text-[10.5px] text-muted-foreground", "{w.progress_speed_label}" }
                            span { class: "text-[12.5px] font-semibold num", "{format_speed(task.speed_bps)}" }
                        }
                        div { class: "flex flex-col gap-0.5 rounded border border-border bg-sidebar px-2 py-1.5",
                            span { class: "text-[10.5px] text-muted-foreground", "{w.progress_eta_label}" }
                            span { class: "text-[12.5px] font-semibold num", "{eta_text}" }
                        }
                        div { class: "flex flex-col gap-0.5 rounded border border-border bg-sidebar px-2 py-1.5",
                            span { class: "text-[10.5px] text-muted-foreground", "{w.progress_size_label}" }
                            span { class: "text-[12.5px] font-semibold num", "{format_bytes(task.downloaded_bytes)} / {total_str}" }
                        }
                    }
                }

                // Dynamic Multi-Segment Work-Stealing Visualizer Bar
                {render_segment_bar(&task, lang)}

                // Collapsible Per-Connection Details Table
                div { class: "overflow-hidden rounded-md border border-border bg-sidebar", "data-testid": "progress-connections-collapsible",
                    button {
                        class: "flex w-full items-center justify-between border-0 bg-transparent px-[11px] py-2 text-[12px] font-semibold text-foreground transition-colors hover:bg-accent",
                        "data-testid": "btn-toggle-connections",
                        onclick: move |_| {
                            let next = !*show_connections.read();
                            show_connections.set(next);
                        },
                        span {
                            if *show_connections.read() {
                                "{w.progress_hide_connections} ({task.segments.len()})"
                            } else {
                                "{w.progress_show_connections} ({task.segments.len()})"
                            }
                        }
                        if *show_connections.read() {
                            IconChevronUp { size: 14 }
                        } else {
                            IconChevronDown { size: 14 }
                        }
                    }
                    if *show_connections.read() {
                        div { class: "flex flex-col gap-2.5 border-t border-border px-[11px] pb-[11px] pt-2.5",
                            {render_connection_table(&task.segments, lang)}
                        }
                    }
                }

                // Per-Task Speed Limiter + Completion Action + Start Minimized Preference
                section { class: "flex flex-col gap-2 rounded-md border border-border bg-card px-3 py-2.5", "data-testid": "progress-controls",
                    div { class: "flex items-center justify-between gap-2",
                        label { class: "inline-flex cursor-pointer items-center gap-[7px] text-[12.5px]",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-progress-speed-limit",
                                checked: *limit_enabled.read(),
                                onchange: move |evt| {
                                    let next = evt.checked();
                                    limit_enabled.set(next);
                                    if !next {
                                        ipc_lim_tog.send_and_refresh_tasks(
                                            MessageBody::SetTaskSpeedLimit {
                                                task_id: tid_lim_tog.clone(),
                                                rate_bps: None,
                                            },
                                        );
                                    }
                                },
                            }
                            span { "{insp.speed_limit_label}" }
                        }
                        div { class: "flex items-center gap-1.5",
                            input {
                                class: "h-6 w-[72px] rounded-md border border-input bg-background px-1.5 text-[11.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-accent-soft disabled:cursor-not-allowed disabled:opacity-50 num",
                                r#type: "number",
                                min: "1",
                                disabled: !*limit_enabled.read(),
                                value: "{limit_kbps_input}",
                                oninput: move |evt| limit_kbps_input.set(evt.value()),
                            }
                            span { class: "shrink-0 text-[11px] text-muted-foreground", "{insp.speed_limit_unit}" }
                            button {
                                class: "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                                disabled: !*limit_enabled.read(),
                                onclick: move |_| {
                                    let kbps = limit_kbps_input.read().trim().parse::<u64>().unwrap_or(0);
                                    let rate_bps = if kbps > 0 { Some(kbps * 1024) } else { None };
                                    ipc_lim_apply.send_and_refresh_tasks(
                                        MessageBody::SetTaskSpeedLimit {
                                            task_id: tid_lim_apply.clone(),
                                            rate_bps,
                                        },
                                    );
                                },
                                "{insp.apply_btn}"
                            }
                        }
                    }

                    div { class: "flex items-center justify-between gap-2",
                        span { class: "text-[11px] text-muted-foreground", "{insp.completion_action_label}" }
                        select {
                            class: "h-7 rounded-md border border-input bg-background px-[7px] text-[12px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-accent-soft disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "select-progress-completion-action",
                            value: "{completion_val}",
                            onchange: move |evt| {
                                ipc_comp.send_and_refresh_tasks(
                                    MessageBody::SetTaskCompletionAction {
                                        task_id: tid_comp.clone(),
                                        action: str_to_completion_action(&evt.value()),
                                    },
                                );
                            },
                            option { value: "none", "{insp.action_none}" }
                            option { value: "open_file", "{insp.action_open_file}" }
                            option { value: "reveal_in_folder", "{insp.action_reveal}" }
                            option { value: "exit_app", "{insp.action_exit}" }
                            option { value: "sleep", "{insp.action_sleep}" }
                            option { value: "shutdown", "{insp.action_shutdown}" }
                        }
                    }

                    label { class: "inline-flex cursor-pointer items-center gap-[7px] text-[12.5px]",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-progress-start-minimized",
                            checked: start_minimized_pref,
                            onchange: move |evt| {
                                bridge_min.send_host(WindowHostCommand::SetProgressStartMinimized(
                                    evt.checked(),
                                ));
                            },
                        }
                        span { "{w.progress_start_minimized}" }
                    }
                }
            }

            footer { class: "flex shrink-0 items-center justify-between gap-2 border-t border-border bg-sidebar px-3.5 py-2.5",
                div { class: "flex flex-wrap items-center gap-1.5",
                    if is_completed {
                        button {
                            class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-2.5 text-[12px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
                            onclick: move |_| {
                                ipc_open.send(MessageBody::OpenTaskFile {
                                    task_id: tid_open.clone(),
                                });
                            },
                            IconFolderOpen { size: 13 }
                            span { "{w.complete_open_file}" }
                        }
                        button {
                            class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12px] font-medium text-foreground transition-colors hover:bg-accent",
                            onclick: move |_| {
                                ipc_reveal.send(MessageBody::RevealTaskInFolder {
                                    task_id: tid_reveal.clone(),
                                });
                            },
                            IconFolder { size: 13 }
                            span { "{w.complete_reveal_folder}" }
                        }
                    } else if is_active {
                        button {
                            class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12px] font-medium text-foreground transition-colors hover:bg-accent",
                            "data-testid": "btn-progress-pause",
                            onclick: move |_| {
                                ipc_pause.send_and_refresh_tasks(MessageBody::CancelTask {
                                    task_id: tid_pause.clone(),
                                });
                            },
                            IconPause { size: 13 }
                            span { "{w.progress_pause_btn}" }
                        }
                    } else {
                        button {
                            class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-2.5 text-[12px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
                            "data-testid": "btn-progress-resume",
                            onclick: move |_| {
                                ipc_resume.send_and_refresh_tasks(MessageBody::ResumeTask {
                                    task_id: tid_resume.clone(),
                                });
                            },
                            IconPlay { size: 13 }
                            span { "{w.progress_resume_btn}" }
                        }
                    }
                }
                button {
                    class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12px] font-medium text-foreground transition-colors hover:bg-accent",
                    "data-testid": "btn-progress-cancel",
                    onclick: move |_| {
                        if !is_completed {
                            ipc_cancel.send_and_refresh_tasks(MessageBody::CancelTask {
                                task_id: tid_cancel.clone(),
                            });
                        }
                        if let Some(ref desktop) = desktop_close {
                            desktop.close();
                        }
                    },
                    IconX { size: 13 }
                    span {
                        if is_completed { "{s.dialogs.close}" } else { "{w.progress_cancel_btn}" }
                    }
                }
            }
        }
    }
}

fn completion_action_to_str(action: TaskCompletionAction) -> &'static str {
    match action {
        TaskCompletionAction::None => "none",
        TaskCompletionAction::OpenFile => "open_file",
        TaskCompletionAction::RevealInFolder => "reveal_in_folder",
        TaskCompletionAction::ExitApp => "exit_app",
        TaskCompletionAction::Sleep => "sleep",
        TaskCompletionAction::Shutdown => "shutdown",
    }
}

fn str_to_completion_action(raw: &str) -> TaskCompletionAction {
    match raw {
        "open_file" => TaskCompletionAction::OpenFile,
        "reveal_in_folder" => TaskCompletionAction::RevealInFolder,
        "exit_app" => TaskCompletionAction::ExitApp,
        "sleep" => TaskCompletionAction::Sleep,
        "shutdown" => TaskCompletionAction::Shutdown,
        _ => TaskCompletionAction::None,
    }
}
