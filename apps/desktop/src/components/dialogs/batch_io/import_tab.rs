use adm_ipc::batch_io::{parse_import_file, BatchTransferEntry};
use adm_ipc::{BatchDownloadItem, MessageBody, MAIN_QUEUE_ID};
use dioxus::prelude::*;
use std::collections::HashSet;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconAlertTriangle, IconDownload, IconUpload};
use crate::state::DesktopState;
use crate::window_ops::pick_open_file;

/// Convert a parsed `.txt` or `.ef2` `BatchTransferEntry` into `BatchDownloadItem` preserving all metadata.
pub fn transfer_entry_to_batch_item(entry: BatchTransferEntry) -> BatchDownloadItem {
    BatchDownloadItem {
        url: entry.url,
        filename: entry.filename,
        referer: entry.referer,
        cookies: entry.cookies,
        user_agent: entry.user_agent,
        username: entry.username,
        password: entry.password,
        description: entry.description,
        headers: entry.headers,
    }
}

#[component]
pub fn ImportTab(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let default_queue = state
        .read()
        .queues
        .first()
        .map(|q| q.queue_id.clone())
        .unwrap_or_else(|| MAIN_QUEUE_ID.to_string());

    let mut raw_text = use_signal(String::new);
    let mut filename_hint = use_signal(|| Option::<String>::None);
    let mut unselected_indices = use_signal(HashSet::<usize>::new);
    let mut category_name = use_signal(String::new);
    let mut queue_id = use_signal(move || default_queue);
    let mut file_error = use_signal(|| Option::<String>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let categories = snap.categories.clone();
    let queues = snap.queues.clone();
    drop(snap);

    let s = tr(lang);
    let d = s.dialogs;
    let b = s.batch_io;

    let current_text = raw_text.read().clone();
    let hint_opt = filename_hint.read().clone();
    let parsed = if current_text.trim().is_empty() {
        Ok(Vec::new())
    } else {
        parse_import_file(&current_text, hint_opt.as_deref())
    };
    let (entries, parse_err) = match parsed {
        Ok(list) => (list, None),
        Err(err) => (Vec::new(), Some(err)),
    };

    let total_entries = entries.len();
    let selected_count = {
        let unsel = unselected_indices.read();
        (0..total_entries).filter(|i| !unsel.contains(i)).count()
    };

    let ipc_submit = ipc.clone();
    let entries_for_submit = entries.clone();
    let err_display = file_error.read().clone().or(parse_err);

    rsx! {
        div { class: "flex flex-col gap-3", "data-testid": "batch-tab-import",
            div { class: "flex flex-wrap items-center justify-between gap-2.5",
                button {
                    r#type: "button",
                    class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                    "data-testid": "btn-pick-import-file",
                    onclick: move |_| {
                        if let Some(path) = pick_open_file(b.pick_file_btn, "ADM Batch (*.ef2, *.txt)", &["ef2", "txt"]) {
                            match std::fs::read_to_string(&path) {
                                Ok(content) => {
                                    let fname = path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string());
                                    filename_hint.set(fname);
                                    unselected_indices.write().clear();
                                    file_error.set(None);
                                    raw_text.set(content);
                                }
                                Err(err) => {
                                    file_error.set(Some(err.to_string()));
                                }
                            }
                        }
                    },
                    IconUpload { size: 13 }
                    span { "{b.pick_file_btn}" }
                }

                if let Some(ref fname) = hint_opt {
                    span { class: "inline-flex h-6 items-center gap-1 rounded-full bg-info-soft px-2 text-[11px] font-semibold text-status-info", "{b.import_loaded_file}: {fname}" }
                }
            }

            div { class: "flex min-w-0 flex-col gap-1.5",
                label { class: "text-[11.5px] font-semibold text-muted-foreground", "{b.import_paste_label}" }
                textarea {
                    class: "w-full min-w-0 resize-y rounded-md border border-input bg-background px-2.5 py-1.5 text-[12.5px] leading-[1.45] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                    rows: "4",
                    "data-testid": "input-batch-import-text",
                    placeholder: "{b.import_paste_placeholder}",
                    value: "{raw_text}",
                    oninput: move |evt| {
                        unselected_indices.write().clear();
                        file_error.set(None);
                        raw_text.set(evt.value());
                    },
                }
            }

            if let Some(err) = err_display {
                div { class: "flex items-center gap-1.5 rounded border border-status-danger/45 bg-danger-soft px-2.5 py-2 text-xs text-status-danger", "data-testid": "batch-import-error",
                    IconAlertTriangle { size: 14 }
                    span { "{err}" }
                }
            }

            div { class: "flex flex-wrap items-center justify-between gap-2.5",
                span { class: "inline-flex h-6 items-center gap-1 rounded-full bg-info-soft px-2 text-[11px] font-semibold text-status-info num", "data-testid": "batch-import-count",
                    "{selected_count} / {total_entries}"
                }
                div { class: "flex items-center gap-2",
                    button {
                        r#type: "button",
                        class: "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        disabled: total_entries == 0,
                        "data-testid": "btn-import-select-all",
                        onclick: move |_| unselected_indices.write().clear(),
                        "{b.select_all}"
                    }
                    button {
                        r#type: "button",
                        class: "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        disabled: total_entries == 0,
                        "data-testid": "btn-import-select-none",
                        onclick: move |_| {
                            let mut unsel = unselected_indices.write();
                            unsel.clear();
                            for idx in 0..total_entries {
                                unsel.insert(idx);
                            }
                        },
                        "{b.select_none}"
                    }
                }
            }

            // Parsed Entries Table with Individual Checkboxes & EF2 Metadata Badges
            div { class: "max-h-[190px] overflow-y-auto rounded-md border border-border bg-background", "data-testid": "batch-import-list",
                if entries.is_empty() {
                    div { class: "p-2 text-center text-[11.5px] text-muted-foreground", "{b.import_empty_hint}" }
                } else {
                    for (idx, item) in entries.iter().enumerate() {
                        {
                            let checked = !unselected_indices.read().contains(&idx);
                            let has_auth = item.username.as_deref().is_some_and(|u| !u.is_empty());
                            let has_cookie = item.cookies.as_deref().is_some_and(|c| !c.is_empty());
                            let has_ref = item.referer.as_deref().is_some_and(|r| !r.is_empty());

                            rsx! {
                                label {
                                    key: "imp-{idx}",
                                    class: "flex items-center gap-2 border-b border-border px-2.5 py-1.5 text-[11.5px] last:border-b-0",
                                    "data-testid": "import-row-{idx}",
                                    input {
                                        r#type: "checkbox",
                                        "data-testid": "chk-import-row-{idx}",
                                        checked: checked,
                                        onchange: move |evt| {
                                            let mut unsel = unselected_indices.write();
                                            if evt.checked() {
                                                unsel.remove(&idx);
                                            } else {
                                                unsel.insert(idx);
                                            }
                                        },
                                    }
                                    span { class: "min-w-0 flex-1 truncate num", title: "{item.url}", "{item.url}" }
                                    span { class: "inline-flex shrink-0 items-center gap-1",
                                        if let Some(ref fname) = item.filename.as_deref().filter(|f| !f.is_empty()) {
                                            span { class: "inline-flex h-5 shrink-0 items-center rounded-full bg-muted px-2 text-[11px] font-medium text-muted-foreground", "{fname}" }
                                        }
                                        if has_ref {
                                            span { class: "inline-flex h-6 items-center gap-1 rounded-full bg-info-soft px-2 text-[11px] font-semibold text-status-info", "{b.meta_referer_pill}" }
                                        }
                                        if has_cookie {
                                            span { class: "inline-flex min-h-[22px] shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-status-warn/35 bg-warning-soft px-2 py-0.5 text-[11px] font-semibold text-status-warn", "{b.meta_cookie_pill}" }
                                        }
                                        if has_auth {
                                            span { class: "inline-flex min-h-[22px] shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-status-warn/35 bg-warning-soft px-2 py-0.5 text-[11px] font-semibold text-status-warn", "{b.meta_auth_pill}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Category & Queue Selectors
            div { class: "grid grid-cols-2 gap-2.5",
                div { class: "flex min-w-0 flex-col gap-1.5",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.category_label}" }
                    select {
                        class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                        "data-testid": "select-batch-import-category",
                        value: "{category_name}",
                        onchange: move |evt| category_name.set(evt.value()),
                        option { value: "", "{d.category_auto}" }
                        for cat in categories.iter() {
                            option { key: "bi-cat-{cat.id}", value: "{cat.name}", "{cat.name}" }
                        }
                    }
                }
                div { class: "flex min-w-0 flex-col gap-1.5",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.queue_label}" }
                    select {
                        class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                        "data-testid": "select-batch-import-queue",
                        value: "{queue_id}",
                        onchange: move |evt| queue_id.set(evt.value()),
                        for q in queues.iter() {
                            option { key: "bi-q-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                        }
                    }
                }
            }

            div { class: "flex items-center justify-end gap-2 pt-1",
                button {
                    r#type: "button",
                    class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                    disabled: selected_count == 0,
                    "data-testid": "btn-submit-batch-import",
                    onclick: move |_| {
                        let unsel = unselected_indices.read();
                        let items: Vec<BatchDownloadItem> = entries_for_submit
                            .iter()
                            .enumerate()
                            .filter(|(idx, _)| !unsel.contains(idx))
                            .map(|(_, e)| transfer_entry_to_batch_item(e.clone()))
                            .collect();
                        if items.is_empty() {
                            return;
                        }
                        let count = items.len();
                        let cat = {
                            let c = category_name.read().trim().to_string();
                            (!c.is_empty()).then_some(c)
                        };
                        let qid = {
                            let q = queue_id.read().trim().to_string();
                            (!q.is_empty()).then_some(q)
                        };
                        ipc_submit.send_and_refresh_tasks(MessageBody::BatchDownloadFiles {
                            items,
                            queue_id: qid,
                            category: cat,
                        });
                        let mut st = state.write();
                        st.ui.transient_notice = Some(format!("{}: {count}", b.batch_submitted_notice));
                        st.close_dialog();
                    },
                    IconDownload { size: 14 }
                    span { "{b.import_submit_btn} ({selected_count})" }
                }
            }
        }
    }
}
