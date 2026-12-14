use adm_ipc::batch_io::extract_clipboard_entries;
use adm_ipc::{MessageBody, MAIN_QUEUE_ID};
use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconClipboard, IconX};
use crate::state::DesktopState;
use crate::window_ops::read_clipboard_text;

#[component]
pub fn ClipboardImportDialog(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let default_queue = state
        .read()
        .queues
        .first()
        .map(|q| q.queue_id.clone())
        .unwrap_or_else(|| MAIN_QUEUE_ID.to_string());

    let mut raw_text = use_signal(String::new);
    let mut category_name = use_signal(String::new);
    let mut queue_id = use_signal(move || default_queue);
    let mut start_now = use_signal(|| true);

    // Auto-read OS clipboard once in live Desktop WebView (skipped under deterministic SSR tests).
    let is_desktop = use_hook(|| try_consume_context::<DesktopContext>().is_some());
    use_hook(move || {
        if is_desktop {
            if let Some(txt) = read_clipboard_text() {
                if !txt.trim().is_empty() {
                    raw_text.set(txt);
                }
            }
        }
    });

    let snap = state.read();
    let lang = snap.ui.language;
    let categories = snap.categories.clone();
    let queues = snap.queues.clone();
    drop(snap);

    let s = tr(lang);
    let d = s.dialogs;
    let current_text = raw_text.read().clone();
    let entries = extract_clipboard_entries(&current_text);
    let entry_count = entries.len();
    let ipc_submit = ipc.clone();

    rsx! {
        div {
            class: "adm-modal-backdrop",
            "data-testid": "dialog-clipboard-import",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "adm-modal adm-modal-lg",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "adm-modal-header",
                    h3 { class: "adm-modal-title",
                        IconClipboard { size: 16 }
                        span { "{d.clipboard_title}" }
                    }
                    button {
                        class: "adm-btn adm-btn-icon adm-btn-subtle",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "adm-modal-body",
                    div { class: "adm-form-row-between",
                        button {
                            class: "adm-btn adm-btn-subtle adm-btn-sm",
                            "data-testid": "btn-read-os-clipboard",
                            onclick: move |_| {
                                if let Some(txt) = read_clipboard_text() {
                                    raw_text.set(txt);
                                }
                            },
                            IconClipboard { size: 13 }
                            span { "{d.clipboard_read_btn}" }
                        }
                        span { class: "adm-pill-info num", "data-testid": "clipboard-url-count",
                            "{d.clipboard_preview_count}: {entry_count}"
                        }
                    }

                    textarea {
                        class: "adm-textarea num",
                        rows: "5",
                        "data-testid": "input-clipboard-text",
                        placeholder: "{d.clipboard_placeholder}",
                        value: "{raw_text}",
                        oninput: move |evt| raw_text.set(evt.value()),
                    }

                    // Live Deduplicated URL Preview
                    div { class: "adm-clipboard-preview", "data-testid": "clipboard-preview-list",
                        if entries.is_empty() {
                            div { class: "adm-insp-empty", "{d.clipboard_empty_preview}" }
                        } else {
                            for (idx, item) in entries.iter().take(100).enumerate() {
                                div { key: "clip-{idx}", class: "adm-clipboard-row",
                                    span { class: "adm-clipboard-idx num", "{idx + 1}" }
                                    span { class: "adm-clipboard-url", title: "{item.url}", "{item.url}" }
                                    if let Some(ref name) = item.filename.as_deref().filter(|n| !n.is_empty()) {
                                        span { class: "adm-cat-pill", "{name}" }
                                    }
                                }
                            }
                        }
                    }

                    // Category, Queue, Start Mode
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.category_label}" }
                            select {
                                class: "adm-select",
                                value: "{category_name}",
                                onchange: move |evt| category_name.set(evt.value()),
                                option { value: "", "{d.category_auto}" }
                                for cat in categories.iter() {
                                    option { key: "clip-cat-{cat.id}", value: "{cat.name}", "{cat.name}" }
                                }
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.queue_label}" }
                            select {
                                class: "adm-select",
                                value: "{queue_id}",
                                onchange: move |evt| queue_id.set(evt.value()),
                                for q in queues.iter() {
                                    option { key: "clip-q-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                                }
                            }
                        }
                    }

                    div { class: "adm-radio-group",
                        button {
                            class: if *start_now.read() { "adm-chip is-active" } else { "adm-chip" },
                            onclick: move |_| start_now.set(true),
                            "{d.start_now}"
                        }
                        button {
                            class: if !*start_now.read() { "adm-chip is-active" } else { "adm-chip" },
                            onclick: move |_| start_now.set(false),
                            "{d.download_later}"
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
                            "data-testid": "btn-submit-clipboard-import",
                            disabled: entry_count == 0,
                            onclick: move |_| {
                                let text = raw_text.read().clone();
                                if extract_clipboard_entries(&text).is_empty() {
                                    return;
                                }
                                let cat = {
                                    let c = category_name.read().trim().to_string();
                                    (!c.is_empty()).then_some(c)
                                };
                                let qid = {
                                    let q = queue_id.read().trim().to_string();
                                    (!q.is_empty()).then_some(q)
                                };
                                ipc_submit.send_and_refresh_tasks(MessageBody::BatchImportClipboard {
                                    text,
                                    queue_id: qid,
                                    category: cat,
                                    start_now: *start_now.read(),
                                });
                                state.write().close_dialog();
                            },
                            "{d.clipboard_import_btn} ({entry_count})"
                        }
                    }
                }
            }
        }
    }
}
