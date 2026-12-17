use adm_ipc::{MessageBody, ZipEntryInfoDto, MAIN_QUEUE_ID};
use dioxus::prelude::*;
use std::path::Path;

use crate::app::IpcHandle;
use crate::format::format_bytes;
use crate::headers::build_request_headers;
use crate::i18n::tr;
use crate::icons::{IconArchive, IconChevronDown, IconChevronUp, IconClock, IconFolderOpen, IconX};
use crate::prefs::save_prefs;
use crate::state::DesktopState;
use crate::window_ops::pick_directory;

#[component]
pub fn AddDownloadDialog(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    initial_url: Option<String>,
) -> Element {
    let defaults = {
        let snap = state.read();
        (
            snap.settings.download_dir.clone(),
            snap.settings.default_max_connections.clamp(1, 32).to_string(),
            snap.queues
                .first()
                .map(|q| q.queue_id.clone())
                .unwrap_or_else(|| MAIN_QUEUE_ID.to_string()),
        )
    };

    let mut url_input = use_signal(move || initial_url.unwrap_or_default());
    let mut history_open = use_signal(|| false);
    let mut filename_input = use_signal(String::new);
    let mut save_dir_input = use_signal(move || defaults.0);
    let mut category_id = use_signal(String::new);
    let mut queue_id = use_signal(move || defaults.2);
    let mut start_now = use_signal(|| true);
    let mut open_publish_on_complete = use_signal(|| false);
    let mut max_conns_input = use_signal(move || defaults.1);
    let mut speed_limit_input = use_signal(String::new);
    let mut checksum_input = use_signal(String::new);

    let mut advanced_open = use_signal(|| false);
    let mut username_input = use_signal(String::new);
    let mut password_input = use_signal(String::new);
    let mut referer_input = use_signal(String::new);
    let mut custom_headers_input = use_signal(String::new);

    let mut zip_loading = use_signal(|| false);
    let mut zip_entries = use_signal(|| Option::<Vec<ZipEntryInfoDto>>::None);
    let mut zip_total_bytes = use_signal(|| 0u64);
    let mut zip_error = use_signal(|| Option::<String>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let url_history = snap.prefs.url_history.clone();
    let categories = snap.categories.clone();
    let queues = snap.queues.clone();
    drop(snap);

    let s = tr(lang);
    let d = s.dialogs;
    let insp = s.inspector;
    let can_submit = !url_input.read().trim().is_empty();

    let cats_for_select = categories.clone();
    let ipc_zip = ipc.clone();
    let ipc_submit = ipc.clone();

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "dialog-add-download",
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
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[14.5px] font-semibold", "{d.add_download_title}" }
                    button {
                        class: "inline-flex h-8 w-8 items-center justify-center whitespace-nowrap rounded-md border border-border bg-card p-0 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    // URL input + persisted URL history dropdown
                    div { class: "flex min-w-0 flex-col gap-1.5",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.url_label}" }
                        div { class: "relative flex w-full items-center gap-1.5",
                            input {
                                class: "h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                r#type: "url",
                                "data-testid": "input-add-url",
                                placeholder: "{d.url_placeholder}",
                                value: "{url_input}",
                                oninput: move |evt| url_input.set(evt.value()),
                            }
                            button {
                                class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                                "data-testid": "btn-url-history",
                                onclick: move |_| {
                                    let next = !*history_open.read();
                                    history_open.set(next);
                                },
                                IconClock { size: 13 }
                                span { "{d.url_history_btn}" }
                            }
                            if *history_open.read() {
                                div {
                                    class: "absolute top-[calc(100%+4px)] right-0 left-0 z-90 flex max-h-[200px] flex-col gap-0.5 overflow-y-auto rounded-lg border border-border bg-popover p-1 shadow-xl",
                                    "data-testid": "url-history-dropdown",
                                    if url_history.is_empty() {
                                        div { class: "px-2.5 py-1.5 text-[11.5px] text-muted-foreground", "{d.url_history_empty}" }
                                    } else {
                                        for item in url_history.iter() {
                                            {
                                                let item_val = item.clone();
                                                rsx! {
                                                    button {
                                                        key: "hist-{item}",
                                                        class: "w-full truncate rounded border-0 bg-transparent px-2 py-1.5 text-left text-xs text-popover-foreground hover:bg-accent",
                                                        title: "{item}",
                                                        onclick: move |_| {
                                                            url_input.set(item_val.clone());
                                                            history_open.set(false);
                                                        },
                                                        "{item}"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Filename + Save Directory
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.filename_label}" }
                            input {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                r#type: "text",
                                placeholder: "{d.filename_placeholder}",
                                value: "{filename_input}",
                                oninput: move |evt| filename_input.set(evt.value()),
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.save_dir_label}" }
                            div { class: "flex w-full items-center gap-1.5",
                                input {
                                    class: "h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                    r#type: "text",
                                    "data-testid": "input-add-save-dir",
                                    value: "{save_dir_input}",
                                    oninput: move |evt| save_dir_input.set(evt.value()),
                                }
                                button {
                                    class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                                    onclick: move |_| {
                                        let cur = save_dir_input.read().clone();
                                        let init = (!cur.trim().is_empty()).then(|| Path::new(cur.as_str()));
                                        if let Some(picked) = pick_directory(init) {
                                            save_dir_input.set(picked.display().to_string());
                                        }
                                    },
                                    IconFolderOpen { size: 13 }
                                    span { "{d.browse}" }
                                }
                            }
                        }
                    }

                    // Category + Queue
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.category_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                value: "{category_id}",
                                onchange: move |evt| {
                                    let val = evt.value();
                                    category_id.set(val.clone());
                                    if let Some(cat) = cats_for_select.iter().find(|c| c.id == val) {
                                        if !cat.save_dir.trim().is_empty() {
                                            save_dir_input.set(cat.save_dir.clone());
                                        }
                                    }
                                },
                                option { value: "", "{d.category_auto}" }
                                for cat in categories.iter() {
                                    option { key: "cat-opt-{cat.id}", value: "{cat.id}", "{cat.name}" }
                                }
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.queue_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                value: "{queue_id}",
                                onchange: move |evt| queue_id.set(evt.value()),
                                for q in queues.iter() {
                                    option { key: "q-opt-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                                }
                            }
                        }
                    }

                    // Start Now vs Download Later
                    div { class: "flex min-w-0 flex-col gap-1.5",
                        div { class: "inline-flex items-center gap-1.5",
                            button {
                                class: if *start_now.read() {
                                    "h-7 rounded-md border border-primary bg-accent-soft px-2.5 text-xs font-semibold text-primary transition-colors"
                                } else {
                                    "h-7 rounded-md border border-border bg-background px-2.5 text-xs text-foreground transition-colors hover:bg-accent"
                                },
                                onclick: move |_| start_now.set(true),
                                "{d.start_now}"
                            }
                            button {
                                class: if !*start_now.read() {
                                    "h-7 rounded-md border border-primary bg-accent-soft px-2.5 text-xs font-semibold text-primary transition-colors"
                                } else {
                                    "h-7 rounded-md border border-border bg-background px-2.5 text-xs text-foreground transition-colors hover:bg-accent"
                                },
                                onclick: move |_| start_now.set(false),
                                "{d.download_later}"
                            }
                        }
                        label { class: "mt-1.5 inline-flex cursor-pointer items-center gap-1.5 text-[12.5px]",
                            input { r#type: "checkbox", "data-testid": "chk-open-publish-draft", checked: *open_publish_on_complete.read(), onchange: move |evt| open_publish_on_complete.set(evt.checked()) }
                            span { "{s.creator.chk_open_publish_on_complete}" }
                        }
                    }

                    // Max Connections, Speed Limit, Expected Checksum
                    div { class: "grid grid-cols-3 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.max_connections_label}" }
                            input {
                                class: "num h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                r#type: "number",
                                min: "1",
                                max: "32",
                                value: "{max_conns_input}",
                                oninput: move |evt| max_conns_input.set(evt.value()),
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.speed_limit_kbps_label}" }
                            input {
                                class: "num h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                r#type: "number",
                                min: "0",
                                value: "{speed_limit_input}",
                                oninput: move |evt| speed_limit_input.set(evt.value()),
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.expected_checksum_label}" }
                            input {
                                class: "num h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                r#type: "text",
                                value: "{checksum_input}",
                                oninput: move |evt| checksum_input.set(evt.value()),
                            }
                        }
                    }

                    // Collapsible Server Auth & Custom HTTP Headers
                    div { class: "overflow-hidden rounded-md border border-border bg-sidebar",
                        button {
                            class: "flex w-full items-center justify-between border-0 bg-transparent px-3 py-2 text-xs font-semibold text-foreground transition-colors hover:bg-accent",
                            "data-testid": "btn-toggle-advanced-headers",
                            onclick: move |_| {
                                let next = !*advanced_open.read();
                                advanced_open.set(next);
                            },
                            span { "{d.advanced_headers_toggle}" }
                            if *advanced_open.read() {
                                IconChevronUp { size: 14 }
                            } else {
                                IconChevronDown { size: 14 }
                            }
                        }
                        if *advanced_open.read() {
                            div { class: "flex flex-col gap-2.5 border-t border-border px-3 py-2.5",
                                div { class: "grid grid-cols-2 gap-2.5",
                                    div { class: "flex min-w-0 flex-col gap-1.5",
                                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.username_label}" }
                                        input {
                                            class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                            r#type: "text",
                                            value: "{username_input}",
                                            oninput: move |evt| username_input.set(evt.value()),
                                        }
                                    }
                                    div { class: "flex min-w-0 flex-col gap-1.5",
                                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.password_label}" }
                                        input {
                                            class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                            r#type: "password",
                                            value: "{password_input}",
                                            oninput: move |evt| password_input.set(evt.value()),
                                        }
                                    }
                                }
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.referer_label}" }
                                    input {
                                        class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                        r#type: "url",
                                        value: "{referer_input}",
                                        oninput: move |evt| referer_input.set(evt.value()),
                                    }
                                }
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.custom_headers_label}" }
                                    textarea {
                                        class: "num w-full min-w-0 resize-y rounded-md border border-input bg-background px-2.5 py-1.5 text-[12.5px] leading-snug text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                        rows: "3",
                                        placeholder: "{d.custom_headers_placeholder}",
                                        value: "{custom_headers_input}",
                                        oninput: move |evt| custom_headers_input.set(evt.value()),
                                    }
                                }
                            }
                        }
                    }

                    if let Some(err) = zip_error.read().as_ref() {
                        div { class: "rounded bg-danger-soft px-2 py-1.5 text-[11.5px] text-status-danger", "{err}" }
                    }
                    if let Some(ref list) = *zip_entries.read() {
                        div { class: "flex flex-col gap-2 rounded-md border border-border bg-sidebar p-2.5", "data-testid": "add-download-zip-preview",
                            div { class: "flex items-center justify-between gap-2",
                                span { class: "inline-flex items-center gap-1 text-xs font-semibold text-foreground", "{insp.zip_title}" }
                                span { class: "num text-[11px] text-muted-foreground", "{list.len()} {insp.zip_entries_count} · {format_bytes(*zip_total_bytes.read())}" }
                            }
                            if list.is_empty() {
                                div { class: "p-2 text-center text-[11.5px] text-muted-foreground", "{insp.zip_empty}" }
                            } else {
                                div { class: "max-h-[170px] overflow-y-auto rounded border border-border bg-background",
                                    for item in list.iter().take(100) {
                                        div { key: "add-zip-{item.path}", class: "flex items-center justify-between gap-2 border-b border-border px-2 py-1 text-[11.5px] last:border-b-0",
                                            span { class: "min-w-0 flex-1 truncate", title: "{item.path}",
                                                if item.is_dir { "📁 " }
                                                "{item.path}"
                                            }
                                            span { class: "num shrink-0 text-[11px] text-muted-foreground", "{format_bytes(item.compressed_size)} → {format_bytes(item.uncompressed_size)}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: "flex shrink-0 items-center justify-between gap-2.5 border-t border-border bg-sidebar px-4 py-3",
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        "data-testid": "btn-add-preview-zip",
                        disabled: !can_submit || *zip_loading.read(),
                        onclick: move |_| {
                            let target_url = url_input.read().trim().to_string();
                            let headers = build_request_headers(
                                &custom_headers_input.read(),
                                &referer_input.read(),
                                &username_input.read(),
                                &password_input.read(),
                            );
                            let client = ipc_zip.clone();
                            zip_loading.set(true);
                            zip_error.set(None);
                            spawn(async move {
                                let resp = client
                                    .request(MessageBody::PreviewRemoteZip {
                                        url: target_url,
                                        headers,
                                        proxy_override: None,
                                    })
                                    .await;
                                zip_loading.set(false);
                                match resp {
                                    Ok(MessageBody::RemoteZipPreviewResult {
                                        total_bytes,
                                        entries,
                                        ..
                                    }) => {
                                        zip_total_bytes.set(total_bytes);
                                        zip_entries.set(Some(entries));
                                    }
                                    Ok(MessageBody::Error { message, .. }) => {
                                        zip_error.set(Some(message));
                                    }
                                    Err(e) => zip_error.set(Some(e)),
                                    _ => {}
                                }
                            });
                        },
                        IconArchive { size: 14 }
                        span {
                            if *zip_loading.read() { "{insp.zip_loading}" } else { "{d.preview_zip_btn}" }
                        }
                    }
                    div { class: "flex items-center gap-2",
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-submit-add-download",
                            disabled: !can_submit,
                            onclick: move |_| {
                                let url = url_input.read().trim().to_string();
                                if url.is_empty() {
                                    return;
                                }
                                let filename = trim_opt(&filename_input.read());
                                let save_dir = trim_opt(&save_dir_input.read());
                                let qid = trim_opt(&queue_id.read());
                                let expected_checksum = trim_opt(&checksum_input.read());
                                let max_connections = max_conns_input
                                    .read()
                                    .trim()
                                    .parse::<usize>()
                                    .ok()
                                    .map(|n| n.clamp(1, 32));
                                let speed_limit_bps = speed_limit_input
                                    .read()
                                    .trim()
                                    .parse::<u64>()
                                    .ok()
                                    .filter(|&k| k > 0)
                                    .map(|k| k.saturating_mul(1024));
                                let mut headers = build_request_headers(
                                    &custom_headers_input.read(),
                                    &referer_input.read(),
                                    &username_input.read(),
                                    &password_input.read(),
                                );
                                if *open_publish_on_complete.read() {
                                    headers.insert("X-ADM-Publish-Draft-On-Complete".into(), "1".into());
                                }
                                let prefs = {
                                    let mut st = state.write();
                                    st.prefs.push_url_history(&url);
                                    st.close_dialog();
                                    st.prefs.clone()
                                };
                                save_prefs(&prefs);

                                ipc_submit.send_and_refresh_tasks(MessageBody::DownloadFile {
                                    url,
                                    filename,
                                    headers,
                                    max_connections,
                                    speed_limit_bps,
                                    conflict_policy: None,
                                    method: None,
                                    post_body_b64: None,
                                    expected_checksum,
                                    proxy_override: None,
                                    save_dir,
                                    queue_id: qid,
                                    start_now: Some(*start_now.read()),
                                    completion_action: None,
                                });
                            },
                            "{d.start_download_btn}"
                        }
                    }
                }
            }
        }
    }
}

fn trim_opt(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
