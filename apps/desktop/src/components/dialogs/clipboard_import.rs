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

    let chip_active = "h-7 rounded-md border border-primary bg-accent-soft px-2.5 text-xs font-semibold text-primary transition-colors";
    let chip_idle = "h-7 rounded-md border border-border bg-background px-2.5 text-xs text-foreground transition-colors hover:bg-accent";

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "dialog-clipboard-import",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "flex max-h-[calc(100vh-44px)] w-full max-w-[640px] flex-col overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "flex shrink-0 items-center justify-between gap-3 border-b border-border bg-sidebar px-4 py-3.5",
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[14.5px] font-semibold",
                        IconClipboard { size: 16 }
                        span { "{d.clipboard_title}" }
                    }
                    button {
                        class: "inline-flex h-8 w-8 items-center justify-center whitespace-nowrap rounded-md border border-border bg-card p-0 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    div { class: "flex flex-wrap items-center justify-between gap-2.5",
                        button {
                            class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-read-os-clipboard",
                            onclick: move |_| {
                                if let Some(txt) = read_clipboard_text() {
                                    raw_text.set(txt);
                                }
                            },
                            IconClipboard { size: 13 }
                            span { "{d.clipboard_read_btn}" }
                        }
                        span { class: "inline-flex h-6 items-center gap-1 rounded-full bg-info-soft px-2 text-[11px] font-semibold text-status-info num", "data-testid": "clipboard-url-count",
                            "{d.clipboard_preview_count}: {entry_count}"
                        }
                    }

                    textarea {
                        class: "w-full min-w-0 resize-y rounded-md border border-input bg-background px-2.5 py-1.5 text-[12.5px] leading-[1.45] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                        rows: "5",
                        "data-testid": "input-clipboard-text",
                        placeholder: "{d.clipboard_placeholder}",
                        value: "{raw_text}",
                        oninput: move |evt| raw_text.set(evt.value()),
                    }

                    // Live Deduplicated URL Preview
                    div { class: "max-h-[170px] overflow-y-auto rounded-md border border-border bg-background", "data-testid": "clipboard-preview-list",
                        if entries.is_empty() {
                            div { class: "p-2 text-center text-[11.5px] text-muted-foreground", "{d.clipboard_empty_preview}" }
                        } else {
                            for (idx, item) in entries.iter().take(100).enumerate() {
                                div { key: "clip-{idx}", class: "flex items-center gap-2 border-b border-border px-2.5 py-1.5 text-[11.5px] last:border-b-0",
                                    span { class: "w-6 shrink-0 text-right text-muted-foreground num", "{idx + 1}" }
                                    span { class: "min-w-0 flex-1 truncate", title: "{item.url}", "{item.url}" }
                                    if let Some(ref name) = item.filename.as_deref().filter(|n| !n.is_empty()) {
                                        span { class: "inline-flex h-5 shrink-0 items-center rounded-full bg-muted px-2 text-[11px] font-medium text-muted-foreground", "{name}" }
                                    }
                                }
                            }
                        }
                    }

                    // Category, Queue, Start Mode
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.category_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                value: "{category_name}",
                                onchange: move |evt| category_name.set(evt.value()),
                                option { value: "", "{d.category_auto}" }
                                for cat in categories.iter() {
                                    option { key: "clip-cat-{cat.id}", value: "{cat.name}", "{cat.name}" }
                                }
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.queue_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                value: "{queue_id}",
                                onchange: move |evt| queue_id.set(evt.value()),
                                for q in queues.iter() {
                                    option { key: "clip-q-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                                }
                            }
                        }
                    }

                    div { class: "inline-flex items-center gap-1.5",
                        button {
                            class: if *start_now.read() { chip_active } else { chip_idle },
                            onclick: move |_| start_now.set(true),
                            "{d.start_now}"
                        }
                        button {
                            class: if !*start_now.read() { chip_active } else { chip_idle },
                            onclick: move |_| start_now.set(false),
                            "{d.download_later}"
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
