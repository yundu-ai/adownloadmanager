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
            class: "adm-modal-backdrop",
            "data-testid": "dialog-batch-save-dir",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "adm-modal",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "adm-modal-header",
                    h3 { class: "adm-modal-title",
                        IconFolderOpen { size: 16 }
                        span { "{d.batch_save_dir_title}" }
                    }
                    button {
                        class: "adm-btn adm-btn-icon adm-btn-subtle",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "adm-modal-body",
                    p { class: "adm-modal-desc",
                        "{d.batch_save_dir_desc} "
                        strong { class: "num", "({count} {s.common.tasks_unit})" }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{d.save_dir_label}" }
                        div { class: "adm-input-row",
                            input {
                                class: "adm-input",
                                r#type: "text",
                                "data-testid": "input-batch-save-dir",
                                value: "{target_dir}",
                                oninput: move |evt| target_dir.set(evt.value()),
                            }
                            button {
                                class: "adm-btn adm-btn-subtle adm-btn-sm",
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

                div { class: "adm-modal-footer",
                    div {}
                    div { class: "adm-modal-footer-right",
                        button {
                            class: "adm-btn adm-btn-subtle",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "adm-btn adm-btn-primary",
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
            class: "adm-modal-backdrop",
            "data-testid": "dialog-delete-tasks",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "adm-modal",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "adm-modal-header",
                    h3 { class: "adm-modal-title is-danger",
                        IconTrash { size: 16 }
                        span { "{d.delete_title}" }
                    }
                    button {
                        class: "adm-btn adm-btn-icon adm-btn-subtle",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "adm-modal-body",
                    p { class: "adm-modal-desc",
                        "{d.delete_desc_prefix} "
                        strong { class: "num", "{count}" }
                        " {s.common.tasks_unit}."
                    }
                    label { class: "adm-check-label adm-delete-file-check",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-delete-local-files",
                            checked: *delete_files.read(),
                            onchange: move |evt| delete_files.set(evt.checked()),
                        }
                        span { "{d.delete_files_checkbox}" }
                    }
                }

                div { class: "adm-modal-footer",
                    div {}
                    div { class: "adm-modal-footer-right",
                        button {
                            class: "adm-btn adm-btn-subtle",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "adm-btn adm-btn-danger",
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
            class: "adm-modal-backdrop is-topmost",
            "data-testid": "dialog-duplicate-url",
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    resolve_duplicate(&mut state, &ipc_esc, &pid_esc, DuplicateUrlAction::Cancel, None);
                }
            },
            div {
                class: "adm-modal",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "adm-modal-header",
                    h3 { class: "adm-modal-title is-warn",
                        IconAlertTriangle { size: 16 }
                        span { "{d.duplicate_title}" }
                    }
                    button {
                        class: "adm-btn adm-btn-icon adm-btn-subtle",
                        title: "{d.cancel}",
                        onclick: move |_| {
                            resolve_duplicate(&mut state, &ipc_cancel, &pid_cancel, DuplicateUrlAction::Cancel, None);
                        },
                        IconX { size: 15 }
                    }
                }

                div { class: "adm-modal-body",
                    p { class: "adm-modal-desc", "{d.duplicate_desc}" }
                    div { class: "adm-dup-card",
                        div { class: "adm-insp-kv",
                            span { class: "adm-insp-k", "{d.url_label}" }
                            span { class: "adm-insp-v adm-break-all", "{pending.url}" }
                        }
                        div { class: "adm-insp-kv",
                            span { class: "adm-insp-k", "{d.duplicate_existing_label}" }
                            span { class: "adm-insp-v",
                                "{pending.existing_filename} · "
                                span { class: "adm-status-badge", "{existing_status_label}" }
                            }
                        }
                        if !pending.existing_output_path.is_empty() {
                            div { class: "adm-insp-kv",
                                span { class: "adm-insp-k", "{s.inspector.meta_save_path}" }
                                span { class: "adm-insp-v adm-break-all", "{pending.existing_output_path}" }
                            }
                        }
                        div { class: "adm-insp-kv",
                            span { class: "adm-insp-k", "{d.duplicate_suggested_label}" }
                            span { class: "adm-insp-v num", "{pending.suggested_filename}" }
                        }
                    }
                }

                div { class: "adm-modal-footer adm-dup-actions",
                    button {
                        class: "adm-btn adm-btn-primary",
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
                        class: "adm-btn adm-btn-subtle",
                        "data-testid": "btn-dup-overwrite",
                        onclick: move |_| {
                            resolve_duplicate(&mut state, &ipc_ovw, &pid_ovw, DuplicateUrlAction::OverwriteExisting, None);
                        },
                        "{d.duplicate_overwrite}"
                    }
                    button {
                        class: "adm-btn adm-btn-subtle",
                        "data-testid": "btn-dup-as-new",
                        onclick: move |_| {
                            resolve_duplicate(&mut state, &ipc_new, &pid_new, DuplicateUrlAction::DownloadAsNew, None);
                        },
                        "{d.duplicate_as_new}"
                    }
                    button {
                        class: "adm-btn adm-btn-subtle",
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
