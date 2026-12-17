use adm_ipc::{ConflictPolicy, MessageBody, TaskCompletionAction};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::inspector::checksum_panel::ChecksumPanel;
use crate::components::inspector::connection_table::render_connection_table;
use crate::components::inspector::segment_bar::render_segment_bar;
use crate::components::inspector::zip_preview_panel::ZipPreviewPanel;
use crate::format::{
    display_host, format_bytes, format_duration, format_local_timestamp, format_speed,
};
use crate::i18n::{localize_status, tr};
use crate::icons::{IconAlertTriangle, IconCopy, IconEdit, IconFilm, IconRadio, IconStop, IconX};
use crate::state::{
    is_completed_status, is_live_recording_task, is_video_download_task, ActiveDialog,
    DesktopState, PublishDraftSeed,
};
use crate::window_ops::write_clipboard_text;

#[component]
pub fn InspectorDrawer(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let mut tracked_id = use_signal(String::new);
    let mut limit_enabled = use_signal(|| false);
    let mut limit_kbps_input = use_signal(|| "512".to_string());
    let mut copied_url = use_signal(|| false);

    let snap = state.read();
    let lang = snap.ui.language;
    let active_task = snap
        .active_inspector_id
        .as_deref()
        .and_then(|id| snap.tasks.get(id))
        .cloned();
    let queue_name = active_task
        .as_ref()
        .map(|t| snap.queue_name(&t.queue_id).to_string())
        .unwrap_or_default();
    drop(snap);

    let s = tr(lang);
    let insp = s.inspector;
    let is_open = active_task.is_some();

    if let Some(ref task) = active_task {
        if *tracked_id.read() != task.task_id {
            tracked_id.set(task.task_id.clone());
            copied_url.set(false);
            match task.speed_limit_bps {
                Some(bps) if bps > 0 => {
                    limit_enabled.set(true);
                    limit_kbps_input.set(((bps / 1024).max(1)).to_string());
                }
                _ => {
                    limit_enabled.set(false);
                    limit_kbps_input.set("512".to_string());
                }
            }
        }
    }

    let drawer_class = if is_open {
        "adm-inspector-drawer is-open w-[376px] max-[980px]:w-[312px] opacity-100 shrink-0 overflow-hidden flex flex-col bg-sidebar border-l border-border translate-x-0 transition-all duration-200 outline-none"
    } else {
        "adm-inspector-drawer w-0 opacity-0 shrink-0 overflow-hidden flex flex-col bg-sidebar border-l-0 border-border translate-x-[14px] transition-all duration-200 outline-none"
    };

    let Some(task) = active_task else {
        return rsx! {
            aside {
                class: "{drawer_class}",
                "data-testid": "inspector-drawer",
                "aria-hidden": "true",
            }
        };
    };

    let tid = task.task_id.clone();
    let is_completed_video = is_completed_status(&task.status) && is_video_download_task(&task);
    let task_for_publish = task.clone();
    let is_live = is_live_recording_task(&task);
    let is_conflict = task.status.eq_ignore_ascii_case("conflict");
    let host = display_host(&task.url);
    let status_label = localize_status(lang, &task.status);
    let completion_val = completion_action_to_str(task.completion_action);

    let tid_stop = tid.clone();
    let tid_c_ren = tid.clone();
    let tid_c_ovw = tid.clone();
    let tid_c_skip = tid.clone();
    let tid_limit = tid.clone();
    let tid_limit_tog = tid.clone();
    let tid_quota = tid.clone();
    let tid_comp = tid.clone();
    let tid_props = tid.clone();
    let url_copy = task.url.clone();

    let ipc_stop = ipc.clone();
    let ipc_c1 = ipc.clone();
    let ipc_c2 = ipc.clone();
    let ipc_c3 = ipc.clone();
    let ipc_limit = ipc.clone();
    let ipc_limit_tog = ipc.clone();
    let ipc_quota = ipc.clone();
    let ipc_comp = ipc.clone();
    let section_cls = "px-[11px] py-2.5 rounded-(--radius) border border-border bg-card flex flex-col gap-2";
    let head_cls = "flex items-center justify-between gap-2";
    let title_cls = "inline-flex items-center gap-[5px] text-xs font-semibold text-foreground";
    let kv_cls = "flex flex-col gap-0.5 text-[11.5px]";
    let kv_num_cls = "flex flex-col gap-0.5 text-[11.5px] num";
    let k_cls = "text-[11px] text-muted-foreground";
    let v_cls = "text-foreground";
    let btn_subtle_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed transition-colors";
    let btn_primary_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[11.5px] font-semibold whitespace-nowrap hover:bg-primary/90 disabled:opacity-45 disabled:cursor-not-allowed transition-colors";

    rsx! {
        aside {
            class: "{drawer_class}",
            "data-testid": "inspector-drawer",
            "data-task-id": "{tid}",
            tabindex: "0",
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().active_inspector_id = None;
                }
            },

            // Header
            div { class: "shrink-0 px-3.5 py-3 border-b border-border flex items-start justify-between gap-2.5 bg-card",
                div { class: "min-w-0 flex-1 flex flex-col gap-1",
                    div { class: "text-[13.5px] font-semibold truncate", title: "{task.filename}", "{task.filename}" }
                    div { class: "flex items-center gap-[7px] min-w-0",
                        span { class: "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-accent-soft text-status-success", "{status_label}" }
                        if !host.is_empty() {
                            span { class: "text-[11px] text-muted-foreground truncate", "{host}" }
                        }
                    }
                }
                button {
                    class: "inline-flex items-center justify-center w-8 h-8 p-0 rounded-(--radius) border border-border bg-card text-foreground hover:bg-accent transition-colors",
                    title: "{insp.close}",
                    "data-testid": "btn-close-inspector",
                    onclick: move |_| state.write().active_inspector_id = None,
                    IconX { size: 15 }
                }
            }

            div { class: "flex-1 min-h-0 overflow-y-auto p-3 flex flex-col gap-2.5",
                // Live Recording Control Banner
                if is_live {
                    section { class: "px-[11px] py-2.5 rounded-(--radius) border border-status-danger/40 bg-danger-soft flex flex-col gap-2", "data-testid": "inspector-live-recording",
                        div { class: "flex items-center gap-1.5 text-[12.5px]",
                            span { class: "w-2 h-2 rounded-full bg-status-danger shrink-0" }
                            IconRadio { size: 14 }
                            strong { "{insp.live_recording_title}" }
                        }
                        div { class: "flex flex-wrap gap-2.5 text-[11.5px] text-foreground num",
                            span { "{insp.live_elapsed}: {format_duration(task.recorded_duration_secs)}" }
                            span { "{insp.live_recorded}: {format_bytes(task.downloaded_bytes)}" }
                            span { "{format_speed(task.speed_bps)}" }
                        }
                        button {
                            class: "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-status-danger/80 bg-status-danger text-[oklch(0.99_0_0)] text-xs font-semibold whitespace-nowrap hover:bg-status-danger/90 disabled:opacity-45 disabled:cursor-not-allowed transition-colors",
                            "data-testid": "btn-stop-live-recording",
                            onclick: move |_| {
                                ipc_stop.send_and_refresh_tasks(MessageBody::StopLiveRecording {
                                    task_id: tid_stop.clone(),
                                });
                            },
                            IconStop { size: 13 }
                            span { "{insp.stop_and_save}" }
                        }
                    }
                }

                // Inline File Conflict Resolution Banner
                if is_conflict {
                    section { class: "px-[11px] py-2.5 rounded-(--radius) border border-status-warning/45 bg-warning-soft flex flex-col gap-2", "data-testid": "inspector-conflict-banner",
                        div { class: "flex items-center gap-1.5 text-[12.5px]",
                            IconAlertTriangle { size: 15 }
                            strong { "{insp.conflict_title}" }
                        }
                        div { class: "flex flex-wrap gap-1.5",
                            button {
                                class: btn_primary_xs,
                                "data-testid": "btn-conflict-rename",
                                onclick: move |_| {
                                    ipc_c1.send_and_refresh_tasks(MessageBody::ResolveConflict {
                                        task_id: tid_c_ren.clone(),
                                        policy: ConflictPolicy::AutoRename,
                                    });
                                },
                                "{insp.conflict_auto_rename}"
                            }
                            button {
                                class: btn_subtle_xs,
                                "data-testid": "btn-conflict-overwrite",
                                onclick: move |_| {
                                    ipc_c2.send_and_refresh_tasks(MessageBody::ResolveConflict {
                                        task_id: tid_c_ovw.clone(),
                                        policy: ConflictPolicy::Overwrite,
                                    });
                                },
                                "{insp.conflict_overwrite}"
                            }
                            button {
                                class: btn_subtle_xs,
                                "data-testid": "btn-conflict-skip",
                                onclick: move |_| {
                                    ipc_c3.send_and_refresh_tasks(MessageBody::ResolveConflict {
                                        task_id: tid_c_skip.clone(),
                                        policy: ConflictPolicy::Skip,
                                    });
                                },
                                "{insp.conflict_skip}"
                            }
                        }
                    }
                }

                // Dynamic Multi-Segment Work-Stealing Visualizer Bar
                {render_segment_bar(&task, lang)}

                // Per-Connection Live Table
                {render_connection_table(&task.segments, lang)}

                // Quick Controls: Speed Limit, Ignore Quota, Completion Action
                section { class: section_cls, "data-testid": "inspector-quick-controls",
                    div { class: head_cls,
                        span { class: title_cls, "{insp.quick_controls_title}" }
                    }
                    div { class: "flex items-center justify-between gap-2",
                        label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                            input {
                                r#type: "checkbox",
                                checked: *limit_enabled.read(),
                                onchange: move |evt| {
                                    let next = evt.checked();
                                    limit_enabled.set(next);
                                    if !next {
                                        ipc_limit_tog.send_and_refresh_tasks(
                                            MessageBody::SetTaskSpeedLimit {
                                                task_id: tid_limit_tog.clone(),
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
                                class: "w-[72px] h-6 px-1.5 rounded-(--radius) border border-input bg-background text-foreground text-[11.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num",
                                r#type: "number",
                                min: "1",
                                disabled: !*limit_enabled.read(),
                                value: "{limit_kbps_input}",
                                oninput: move |evt| limit_kbps_input.set(evt.value()),
                            }
                            span { class: "text-[11px] text-muted-foreground shrink-0", "{insp.speed_limit_unit}" }
                            button {
                                class: btn_subtle_xs,
                                disabled: !*limit_enabled.read(),
                                onclick: move |_| {
                                    let kbps = limit_kbps_input.read().trim().parse::<u64>().unwrap_or(0);
                                    let rate_bps = if kbps > 0 { Some(kbps * 1024) } else { None };
                                    ipc_limit.send_and_refresh_tasks(MessageBody::SetTaskSpeedLimit {
                                        task_id: tid_limit.clone(),
                                        rate_bps,
                                    });
                                },
                                "{insp.apply_btn}"
                            }
                        }
                    }

                    label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-ignore-quota",
                            checked: task.ignore_quota,
                            onchange: move |evt| {
                                let next = evt.checked();
                                ipc_quota.send_and_refresh_tasks(MessageBody::UpdateTaskProperties {
                                    task_id: tid_quota.clone(),
                                    url: None,
                                    filename: None,
                                    save_dir: None,
                                    referer: None,
                                    description: None,
                                    headers: None,
                                    speed_limit_bps: None,
                                    expected_checksum: None,
                                    force_sync_without_validator: None,
                                    ignore_quota: Some(next),
                                });
                            },
                        }
                        span { "{insp.ignore_quota_label}" }
                    }

                    div { class: "flex items-center justify-between gap-2",
                        span { class: k_cls, "{insp.completion_action_label}" }
                        select {
                            class: "min-w-0 h-7 px-[7px] rounded-(--radius) border border-input bg-background text-foreground text-xs transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft",
                            "data-testid": "select-completion-action",
                            value: "{completion_val}",
                            onchange: move |evt| {
                                let act = str_to_completion_action(&evt.value());
                                ipc_comp.send_and_refresh_tasks(
                                    MessageBody::SetTaskCompletionAction {
                                        task_id: tid_comp.clone(),
                                        action: act,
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
                }

                // Checksum Verification Panel
                ChecksumPanel {
                    state,
                    ipc: ipc.clone(),
                    task_id: tid.clone(),
                    expected_checksum: task.expected_checksum.clone(),
                    actual_checksum: task.actual_checksum.clone(),
                    checksum_status: task.checksum_status.clone(),
                    post_process_result: task.post_process_result.clone(),
                    lang,
                }

                // Remote ZIP Preview Panel
                ZipPreviewPanel {
                    ipc: ipc.clone(),
                    task_id: tid.clone(),
                    url: task.url.clone(),
                    headers: task.headers.clone(),
                    lang,
                }

                // Task Metadata
                section { class: section_cls, "data-testid": "inspector-metadata",
                    div { class: head_cls,
                        span { class: title_cls, "{insp.metadata_title}" }
                        div { class: "flex items-center gap-1.5",
                            if is_completed_video {
                                button {
                                    class: btn_primary_xs,
                                    "data-testid": "btn-inspector-publish",
                                    onclick: move |_| {
                                        let seed = PublishDraftSeed::from_download_task(&task_for_publish);
                                        state.write().open_dialog(ActiveDialog::PublishDraft(seed));
                                    },
                                    IconFilm { size: 12 }
                                    span { "{s.creator.action_publish_to_platform}" }
                                }
                            }
                            button {
                                class: btn_subtle_xs,
                                onclick: move |_| {
                                    state.write().open_dialog(ActiveDialog::TaskProperties {
                                        task_id: tid_props.clone(),
                                    });
                                },
                                IconEdit { size: 12 }
                                span { "{insp.edit_properties_btn}" }
                            }
                        }
                    }
                    div { class: kv_cls,
                        span { class: k_cls, "{insp.meta_url}" }
                        div { class: "flex items-start justify-between gap-1.5",
                            span { class: "text-foreground break-all", "{task.url}" }
                            button {
                                class: "inline-flex items-center justify-center w-[22px] h-[22px] p-0 shrink-0 rounded-sm border border-border bg-card text-muted-foreground text-xs leading-none hover:bg-accent hover:text-foreground transition-colors",
                                title: "{s.context_menu.copy_url}",
                                onclick: move |_| {
                                    if write_clipboard_text(&url_copy) {
                                        copied_url.set(true);
                                    }
                                },
                                IconCopy { size: 12 }
                            }
                        }
                        if *copied_url.read() {
                            span { class: "text-[11px] text-status-success font-semibold", "{insp.copy_done}" }
                        }
                    }
                    div { class: kv_cls,
                        span { class: k_cls, "{insp.meta_save_path}" }
                        span { class: "text-foreground break-all", "{task.output_path}" }
                    }
                    div { class: kv_cls,
                        span { class: k_cls, "{s.table.col_queue} / {s.table.col_category}" }
                        span { class: v_cls, "{queue_name} · {task.category}" }
                    }
                    if let Some(ref referer) = task.referer.as_deref().filter(|v| !v.is_empty()) {
                        div { class: kv_cls,
                            span { class: k_cls, "{insp.meta_referer}" }
                            span { class: "text-foreground break-all", "{referer}" }
                        }
                    }
                    if let Some(ref desc) = task.description.as_deref().filter(|v| !v.is_empty()) {
                        div { class: kv_cls,
                            span { class: k_cls, "{insp.meta_description}" }
                            span { class: v_cls, "{desc}" }
                        }
                    }
                    div { class: kv_num_cls,
                        span { class: k_cls, "{insp.meta_created_at}" }
                        span { class: v_cls, "{format_local_timestamp(task.created_at)}" }
                    }
                    div { class: kv_num_cls,
                        span { class: k_cls, "{insp.meta_last_attempt}" }
                        span { class: v_cls,
                            "{task.last_attempt_at.map(format_local_timestamp).unwrap_or_else(|| \"—\".to_string())}"
                        }
                    }
                    if task.retry_count > 0 {
                        div { class: kv_num_cls,
                            span { class: k_cls, "{insp.meta_retries}" }
                            span { class: v_cls, "{task.retry_count}" }
                        }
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
