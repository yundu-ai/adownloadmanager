use adm_ipc::{MessageBody, MAIN_QUEUE_ID};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconAlertTriangle, IconCopy, IconRefresh, IconSave};
use crate::state::DesktopState;
use crate::window_ops::{pick_save_file, write_clipboard_text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportScope {
    All,
    Selected,
    Queue,
}

#[component]
pub fn ExportTab(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let default_queue = state
        .read()
        .queues
        .first()
        .map(|q| q.queue_id.clone())
        .unwrap_or_else(|| MAIN_QUEUE_ID.to_string());

    let mut scope = use_signal(|| ExportScope::All);
    let mut format = use_signal(|| "ef2".to_string());
    let mut target_queue_id = use_signal(move || default_queue);
    let mut preview = use_signal(String::new);
    let mut exported_count = use_signal(|| 0usize);
    let mut busy = use_signal(|| false);
    let mut error_msg = use_signal(|| Option::<String>::None);
    let mut feedback = use_signal(|| Option::<String>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let queues = snap.queues.clone();
    let selected_ids = snap.selected_ids.clone();
    drop(snap);

    let b = tr(lang).batch_io;
    let cur_scope = *scope.read();
    let cur_fmt = format.read().clone();
    let preview_str = preview.read().clone();
    let is_busy = *busy.read();
    let selected_len = selected_ids.len();

    let ipc_gen = ipc.clone();
    let sel_ids_gen = selected_ids.clone();

    rsx! {
        div { class: "adm-sched-form", "data-testid": "batch-tab-export",
            // Scope Selector
            div { class: "adm-field",
                label { class: "adm-label", "{b.export_scope_label}" }
                div { class: "adm-chip-group",
                    button {
                        r#type: "button",
                        class: if cur_scope == ExportScope::All { "adm-chip is-active" } else { "adm-chip" },
                        "data-testid": "btn-export-scope-all",
                        onclick: move |_| scope.set(ExportScope::All),
                        "{b.scope_all}"
                    }
                    button {
                        r#type: "button",
                        class: if cur_scope == ExportScope::Selected { "adm-chip is-active" } else { "adm-chip" },
                        disabled: selected_len == 0,
                        "data-testid": "btn-export-scope-selected",
                        onclick: move |_| scope.set(ExportScope::Selected),
                        "{b.scope_selected} ({selected_len})"
                    }
                    button {
                        r#type: "button",
                        class: if cur_scope == ExportScope::Queue { "adm-chip is-active" } else { "adm-chip" },
                        "data-testid": "btn-export-scope-queue",
                        onclick: move |_| scope.set(ExportScope::Queue),
                        "{b.scope_queue}"
                    }
                }
            }

            if cur_scope == ExportScope::Queue {
                div { class: "adm-field",
                    select {
                        class: "adm-select",
                        "data-testid": "select-export-queue",
                        value: "{target_queue_id}",
                        onchange: move |evt| target_queue_id.set(evt.value()),
                        for q in queues.iter() {
                            option { key: "exp-q-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                        }
                    }
                }
            }

            // Format Selector (ef2 / txt)
            div { class: "adm-form-row-between",
                div { class: "adm-field",
                    label { class: "adm-label", "{b.export_format_label}" }
                    div { class: "adm-chip-group",
                        button {
                            r#type: "button",
                            class: if cur_fmt == "ef2" { "adm-chip is-active" } else { "adm-chip" },
                            "data-testid": "btn-export-fmt-ef2",
                            onclick: move |_| format.set("ef2".into()),
                            "{b.format_ef2}"
                        }
                        button {
                            r#type: "button",
                            class: if cur_fmt == "txt" { "adm-chip is-active" } else { "adm-chip" },
                            "data-testid": "btn-export-fmt-txt",
                            onclick: move |_| format.set("txt".into()),
                            "{b.format_txt}"
                        }
                    }
                }

                button {
                    r#type: "button",
                    class: "adm-btn adm-btn-primary adm-btn-sm",
                    disabled: is_busy,
                    "data-testid": "btn-generate-export",
                    onclick: move |_| {
                        let req_fmt = format.read().clone();
                        let (req_ids, req_qid) = match *scope.read() {
                            ExportScope::All => (Vec::new(), None),
                            ExportScope::Selected => (sel_ids_gen.clone(), None),
                            ExportScope::Queue => (Vec::new(), Some(target_queue_id.read().clone())),
                        };
                        let ipc_c = ipc_gen.clone();
                        busy.set(true);
                        error_msg.set(None);
                        feedback.set(None);
                        spawn(async move {
                            match ipc_c
                                .request(MessageBody::ExportTasks {
                                    format: req_fmt,
                                    task_ids: req_ids,
                                    queue_id: req_qid,
                                })
                                .await
                            {
                                Ok(MessageBody::ExportedTasks { content, count, .. }) => {
                                    preview.set(content);
                                    exported_count.set(count);
                                }
                                Ok(MessageBody::Error { message, .. }) => {
                                    error_msg.set(Some(message));
                                }
                                Err(err) => {
                                    error_msg.set(Some(err));
                                }
                                _ => {}
                            }
                            busy.set(false);
                        });
                    },
                    IconRefresh { size: 13 }
                    span {
                        if is_busy { "{b.generating_label}" } else { "{b.generate_btn}" }
                    }
                }
            }

            if let Some(err) = error_msg.read().clone() {
                div { class: "adm-batch-error", "data-testid": "batch-export-error",
                    IconAlertTriangle { size: 14 }
                    span { "{err}" }
                }
            }

            // Generated Output Preview
            div { class: "adm-field",
                div { class: "adm-form-row-between",
                    label { class: "adm-label", "{b.export_preview_label}" }
                    if *exported_count.read() > 0 {
                        span { class: "adm-pill-info num", "{exported_count} items" }
                    }
                }
                textarea {
                    class: "adm-textarea adm-batch-export-preview num",
                    readonly: true,
                    "data-testid": "batch-export-preview",
                    placeholder: "{b.export_empty_hint}",
                    value: "{preview_str}",
                }
            }

            if let Some(msg) = feedback.read().clone() {
                span { class: "adm-field-hint", "{msg}" }
            }

            div { class: "adm-sched-save-bar",
                div { class: "adm-grab-footer-group",
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-subtle",
                        disabled: preview_str.trim().is_empty(),
                        "data-testid": "btn-copy-export",
                        onclick: move |_| {
                            let content = preview.read().clone();
                            if write_clipboard_text(&content) {
                                feedback.set(Some(b.copied_notice.to_string()));
                                state.write().ui.transient_notice = Some(b.copied_notice.to_string());
                            }
                        },
                        IconCopy { size: 14 }
                        span { "{b.copy_clipboard_btn}" }
                    }
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-primary",
                        disabled: preview_str.trim().is_empty(),
                        "data-testid": "btn-save-export-file",
                        onclick: move |_| {
                            let fmt = format.read().clone();
                            let (default_name, filter_name, exts): (&str, &str, &[&str]) = if fmt == "ef2" {
                                ("adm-tasks.ef2", "IDM EF2 (*.ef2)", &["ef2"])
                            } else {
                                ("adm-tasks.txt", "Text URL List (*.txt)", &["txt"])
                            };
                            if let Some(path) = pick_save_file(b.save_file_btn, default_name, filter_name, exts) {
                                match std::fs::write(&path, preview.read().as_bytes()) {
                                    Ok(()) => {
                                        let notice = format!("{}: {}", b.saved_file_notice, path.display());
                                        feedback.set(Some(notice.clone()));
                                        state.write().ui.transient_notice = Some(notice);
                                    }
                                    Err(err) => {
                                        error_msg.set(Some(err.to_string()));
                                    }
                                }
                            }
                        },
                        IconSave { size: 14 }
                        span { "{b.save_file_btn}" }
                    }
                }
            }
        }
    }
}
