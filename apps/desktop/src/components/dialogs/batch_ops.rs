use adm_ipc::{DuplicateUrlAction, MessageBody};
use dioxus::prelude::*;
use std::path::Path;

use crate::app::IpcHandle;
use crate::i18n::{localize_status, tr};
use crate::icons::{IconAlertTriangle, IconFolderOpen, IconTrash, IconX};
use crate::state::{DesktopState, DuplicateUrlPending};
use crate::window_ops::pick_directory;

#[component]
pub fn BatchSaveDirDialog(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    task_ids: Vec<String>,
) -> Element {
    let default_dir = state.read().settings.download_dir.clone();
    let mut target_dir = use_signal(move || default_dir);

    let lang = state.read().ui.language;
    let s = tr(lang);
    let d = s.dialogs;
    let count = task_ids.len();
    let can_submit = !task_ids.is_empty() && !target_dir.read().trim().is_empty();

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "dialog-batch-save-dir",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "flex max-h-[calc(100vh-44px)] w-full max-w-[500px] flex-col overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "flex shrink-0 items-center justify-between gap-3 border-b border-border bg-sidebar px-4 py-3.5",
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[14.5px] font-semibold",
                        IconFolderOpen { size: 16 }
                        span { "{d.batch_save_dir_title}" }
                    }
                    button {
                        class: "inline-flex h-8 w-8 items-center justify-center whitespace-nowrap rounded-md border border-border bg-card p-0 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    p { class: "m-0 text-[12.5px] text-muted-foreground",
                        "{d.batch_save_dir_desc} "
                        strong { class: "num", "({count} {s.common.tasks_unit})" }
                    }
                    div { class: "flex min-w-0 flex-col gap-1.5",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.save_dir_label}" }
                        div { class: "flex w-full items-center gap-1.5",
                            input {
                                class: "h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                r#type: "text",
                                "data-testid": "input-batch-save-dir",
                                value: "{target_dir}",
                                oninput: move |evt| target_dir.set(evt.value()),
                            }
                            button {
                                class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                                onclick: move |_| {
                                    let cur = target_dir.read().clone();
                                    let init = (!cur.trim().is_empty()).then(|| Path::new(cur.as_str()));
                                    if let Some(picked) = pick_directory(init) {
                                        target_dir.set(picked.display().to_string());
                                    }
                                },
                                IconFolderOpen { size: 13 }
                                span { "{d.browse}" }
                            }
                        }
                    }
                }

                div { class: "flex shrink-0 items-center justify-between gap-2.5 border-t border-border bg-sidebar px-4 py-3",
                    div {}
                    div { class: "flex items-center gap-2",
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-confirm-batch-save-dir",
                            disabled: !can_submit,
                            onclick: move |_| {
                                let dir = target_dir.read().trim().to_string();
                                if dir.is_empty() || task_ids.is_empty() {
                                    return;
                                }
                                ipc.send_and_refresh_tasks(MessageBody::BatchChangeSaveDir {
                                    task_ids: task_ids.clone(),
                                    target_dir: dir,
                                });
                                state.write().close_dialog();
                            },
                            "{d.batch_save_dir_confirm}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn DeleteTasksDialog(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    task_ids: Vec<String>,
) -> Element {
    let mut delete_files = use_signal(|| false);

    let lang = state.read().ui.language;
    let s = tr(lang);
    let d = s.dialogs;
    let count = task_ids.len();

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "dialog-delete-tasks",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "flex max-h-[calc(100vh-44px)] w-full max-w-[500px] flex-col overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "flex shrink-0 items-center justify-between gap-3 border-b border-border bg-sidebar px-4 py-3.5",
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[14.5px] font-semibold text-status-danger",
                        IconTrash { size: 16 }
                        span { "{d.delete_title}" }
                    }
                    button {
                        class: "inline-flex h-8 w-8 items-center justify-center whitespace-nowrap rounded-md border border-border bg-card p-0 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    p { class: "m-0 text-[12.5px] text-muted-foreground",
                        "{d.delete_desc_prefix} "
                        strong { class: "num", "{count}" }
                        " {s.common.tasks_unit}."
                    }
                    label { class: "inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-status-danger/35 bg-danger-soft px-3 py-2 text-[12.5px]",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-delete-local-files",
                            checked: *delete_files.read(),
                            onchange: move |evt| delete_files.set(evt.checked()),
                        }
                        span { "{d.delete_files_checkbox}" }
                    }
                }

                div { class: "flex shrink-0 items-center justify-between gap-2.5 border-t border-border bg-sidebar px-4 py-3",
                    div {}
                    div { class: "flex items-center gap-2",
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-destructive/80 bg-destructive px-3 text-[12.5px] font-semibold text-white transition-colors hover:bg-destructive/90 disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-confirm-delete-tasks",
                            disabled: count == 0,
                            onclick: move |_| {
                                let rm_disk = *delete_files.read();
                                for tid in task_ids.iter() {
                                    ipc.send(MessageBody::DeleteTask {
                                        task_id: tid.clone(),
                                        delete_file: rm_disk,
                                    });
                                }
                                ipc.send(MessageBody::ListTasks);
                                {
                                    let mut st = state.write();
                                    st.selected_ids.retain(|id| !task_ids.contains(id));
                                    if st.active_inspector_id.as_ref().is_some_and(|id| task_ids.contains(id)) {
                                        st.active_inspector_id = None;
                                    }
                                    st.close_dialog();
                                }
                            },
                            "{d.delete_confirm_btn}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn DuplicateUrlModal(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    pending: DuplicateUrlPending,
) -> Element {
    let lang = state.read().ui.language;
    let s = tr(lang);
    let d = s.dialogs;
    let existing_status_label = localize_status(lang, &pending.existing_status);

    let pid_open = pending.pending_id.clone();
    let pid_ovw = pending.pending_id.clone();
    let pid_new = pending.pending_id.clone();
    let pid_cancel = pending.pending_id.clone();
    let pid_cancel_btn = pending.pending_id.clone();
    let pid_esc = pending.pending_id.clone();
    let existing_tid = pending.existing_task_id.clone();

    let ipc_open = ipc.clone();
    let ipc_ovw = ipc.clone();
    let ipc_new = ipc.clone();
    let ipc_cancel = ipc.clone();
    let ipc_cancel_btn = ipc.clone();
    let ipc_esc = ipc.clone();

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-95 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "dialog-duplicate-url",
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    resolve_duplicate(&mut state, &ipc_esc, &pid_esc, DuplicateUrlAction::Cancel, None);
                }
            },
            div {
                class: "flex max-h-[calc(100vh-44px)] w-full max-w-[500px] flex-col overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "flex shrink-0 items-center justify-between gap-3 border-b border-border bg-sidebar px-4 py-3.5",
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[14.5px] font-semibold text-status-warning",
                        IconAlertTriangle { size: 16 }
                        span { "{d.duplicate_title}" }
                    }
                    button {
                        class: "inline-flex h-8 w-8 items-center justify-center whitespace-nowrap rounded-md border border-border bg-card p-0 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        title: "{d.cancel}",
                        onclick: move |_| {
                            resolve_duplicate(&mut state, &ipc_cancel, &pid_cancel, DuplicateUrlAction::Cancel, None);
                        },
                        IconX { size: 15 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    p { class: "m-0 text-[12.5px] text-muted-foreground", "{d.duplicate_desc}" }
                    div { class: "flex flex-col gap-2 rounded-md border border-border bg-sidebar px-3 py-2.5",
                        div { class: "flex flex-col gap-0.5 text-[11.5px]",
                            span { class: "text-[11px] text-muted-foreground", "{d.url_label}" }
                            span { class: "break-all text-foreground", "{pending.url}" }
                        }
                        div { class: "flex flex-col gap-0.5 text-[11.5px]",
                            span { class: "text-[11px] text-muted-foreground", "{d.duplicate_existing_label}" }
                            span { class: "text-foreground",
                                "{pending.existing_filename} · "
                                span { class: "inline-flex h-[22px] items-center gap-1 rounded-full bg-muted px-2 text-[11.5px] font-semibold text-muted-foreground", "{existing_status_label}" }
                            }
                        }
                        if !pending.existing_output_path.is_empty() {
                            div { class: "flex flex-col gap-0.5 text-[11.5px]",
                                span { class: "text-[11px] text-muted-foreground", "{s.inspector.meta_save_path}" }
                                span { class: "break-all text-foreground", "{pending.existing_output_path}" }
                            }
                        }
                        div { class: "flex flex-col gap-0.5 text-[11.5px]",
                            span { class: "text-[11px] text-muted-foreground", "{d.duplicate_suggested_label}" }
                            span { class: "num text-foreground", "{pending.suggested_filename}" }
                        }
                    }
                }

                div { class: "flex shrink-0 flex-wrap items-center justify-end gap-2.5 border-t border-border bg-sidebar px-4 py-3",
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                        "data-testid": "btn-dup-open-existing",
                        onclick: move |_| {
                            resolve_duplicate(
                                &mut state,
                                &ipc_open,
                                &pid_open,
                                DuplicateUrlAction::OpenExisting,
                                Some(&existing_tid),
                            );
                        },
                        "{d.duplicate_open_existing}"
                    }
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        "data-testid": "btn-dup-overwrite",
                        onclick: move |_| {
                            resolve_duplicate(&mut state, &ipc_ovw, &pid_ovw, DuplicateUrlAction::OverwriteExisting, None);
                        },
                        "{d.duplicate_overwrite}"
                    }
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        "data-testid": "btn-dup-as-new",
                        onclick: move |_| {
                            resolve_duplicate(&mut state, &ipc_new, &pid_new, DuplicateUrlAction::DownloadAsNew, None);
                        },
                        "{d.duplicate_as_new}"
                    }
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        "data-testid": "btn-dup-cancel",
                        onclick: move |_| {
                            resolve_duplicate(&mut state, &ipc_cancel_btn, &pid_cancel_btn, DuplicateUrlAction::Cancel, None);
                        },
                        "{d.cancel}"
                    }
                }
            }
        }
    }
}

fn resolve_duplicate(
    state: &mut Signal<DesktopState>,
    ipc: &IpcHandle,
    pending_id: &str,
    action: DuplicateUrlAction,
    select_existing_id: Option<&str>,
) {
    ipc.send_and_refresh_tasks(MessageBody::ResolveDuplicateUrl {
        pending_id: pending_id.to_string(),
        action,
    });
    let mut st = state.write();
    st.pending_duplicates.retain(|d| d.pending_id != pending_id);
    if let Some(tid) = select_existing_id {
        st.select_single(tid);
    }
}
