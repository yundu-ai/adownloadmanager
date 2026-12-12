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
            class: "adm-modal-backdrop",
            "data-testid": "dialog-add-download",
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
                    h3 { class: "adm-modal-title", "{d.add_download_title}" }
                    button {
                        class: "adm-btn adm-btn-icon adm-btn-subtle",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "adm-modal-body",
                    // URL input + persisted URL history dropdown
                    div { class: "adm-field",
                        label { class: "adm-label", "{d.url_label}" }
                        div { class: "adm-input-row adm-popover-anchor",
                            input {
                                class: "adm-input",
                                r#type: "url",
                                "data-testid": "input-add-url",
                                placeholder: "{d.url_placeholder}",
                                value: "{url_input}",
                                oninput: move |evt| url_input.set(evt.value()),
                            }
                            button {
                                class: "adm-btn adm-btn-subtle adm-btn-sm",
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
                                    class: "adm-url-history-dropdown",
                                    "data-testid": "url-history-dropdown",
                                    if url_history.is_empty() {
                                        div { class: "adm-menu-hint", "{d.url_history_empty}" }
                                    } else {
                                        for item in url_history.iter() {
                                            {
                                                let item_val = item.clone();
                                                rsx! {
                                                    button {
                                                        key: "hist-{item}",
                                                        class: "adm-url-history-item",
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
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.filename_label}" }
                            input {
                                class: "adm-input",
                                r#type: "text",
                                placeholder: "{d.filename_placeholder}",
                                value: "{filename_input}",
                                oninput: move |evt| filename_input.set(evt.value()),
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.save_dir_label}" }
                            div { class: "adm-input-row",
                                input {
                                    class: "adm-input",
                                    r#type: "text",
                                    "data-testid": "input-add-save-dir",
                                    value: "{save_dir_input}",
                                    oninput: move |evt| save_dir_input.set(evt.value()),
                                }
                                button {
                                    class: "adm-btn adm-btn-subtle adm-btn-sm",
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
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.category_label}" }
                            select {
                                class: "adm-select",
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
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.queue_label}" }
                            select {
                                class: "adm-select",
                                value: "{queue_id}",
                                onchange: move |evt| queue_id.set(evt.value()),
                                for q in queues.iter() {
                                    option { key: "q-opt-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                                }
                            }
                        }
                    }

                    // Start Now vs Download Later
                    div { class: "adm-field",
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
                        label { class: "adm-check-row", style: "margin-top: 6px;",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-open-publish-draft",
                                checked: *open_publish_on_complete.read(),
                                onchange: move |evt| open_publish_on_complete.set(evt.checked()),
                            }
                            span { "{s.creator.chk_open_publish_on_complete}" }
                        }
                    }

                    // Max Connections, Speed Limit, Expected Checksum
                    div { class: "adm-form-grid-3",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.max_connections_label}" }
                            input {
                                class: "adm-input num",
                                r#type: "number",
                                min: "1",
                                max: "32",
                                value: "{max_conns_input}",
                                oninput: move |evt| max_conns_input.set(evt.value()),
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.speed_limit_kbps_label}" }
                            input {
                                class: "adm-input num",
                                r#type: "number",
                                min: "0",
                                value: "{speed_limit_input}",
                                oninput: move |evt| speed_limit_input.set(evt.value()),
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.expected_checksum_label}" }
                            input {
                                class: "adm-input num",
                                r#type: "text",
                                value: "{checksum_input}",
                                oninput: move |evt| checksum_input.set(evt.value()),
                            }
                        }
                    }

                    // Collapsible Server Auth & Custom HTTP Headers
                    div { class: "adm-collapsible",
                        button {
                            class: "adm-collapsible-trigger",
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
                            div { class: "adm-collapsible-body",
                                div { class: "adm-form-grid-2",
                                    div { class: "adm-field",
                                        label { class: "adm-label", "{d.username_label}" }
                                        input {
                                            class: "adm-input",
                                            r#type: "text",
                                            value: "{username_input}",
                                            oninput: move |evt| username_input.set(evt.value()),
                                        }
                                    }
                                    div { class: "adm-field",
                                        label { class: "adm-label", "{d.password_label}" }
                                        input {
                                            class: "adm-input",
                                            r#type: "password",
                                            value: "{password_input}",
                                            oninput: move |evt| password_input.set(evt.value()),
                                        }
                                    }
                                }
                                div { class: "adm-field",
                                    label { class: "adm-label", "{d.referer_label}" }
                                    input {
                                        class: "adm-input",
                                        r#type: "url",
                                        value: "{referer_input}",
                                        oninput: move |evt| referer_input.set(evt.value()),
                                    }
                                }
                                div { class: "adm-field",
                                    label { class: "adm-label", "{d.custom_headers_label}" }
                                    textarea {
                                        class: "adm-textarea num",
                                        rows: "3",
                                        placeholder: "{d.custom_headers_placeholder}",
                                        value: "{custom_headers_input}",
                                        oninput: move |evt| custom_headers_input.set(evt.value()),
                                    }
                                }
                            }
                        }
                    }

                    // Inline Remote ZIP Preview Results
                    if let Some(err) = zip_error.read().as_ref() {
                        div { class: "adm-inline-error", "{err}" }
                    }
                    if let Some(ref list) = *zip_entries.read() {
                        div { class: "adm-zip-preview-box", "data-testid": "add-download-zip-preview",
                            div { class: "adm-insp-section-head",
                                span { class: "adm-insp-section-title", "{insp.zip_title}" }
                                span { class: "adm-insp-stat num",
                                    "{list.len()} {insp.zip_entries_count} · {format_bytes(*zip_total_bytes.read())}"
                                }
                            }
                            if list.is_empty() {
                                div { class: "adm-insp-empty", "{insp.zip_empty}" }
                            } else {
                                div { class: "adm-zip-list",
                                    for item in list.iter().take(100) {
                                        div { key: "add-zip-{item.path}", class: "adm-zip-row",
                                            span { class: "adm-zip-path", title: "{item.path}",
                                                if item.is_dir { "📁 " } else { "" }
                                                "{item.path}"
                                            }
                                            span { class: "adm-zip-sizes num",
                                                "{format_bytes(item.compressed_size)} → {format_bytes(item.uncompressed_size)}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: "adm-modal-footer",
                    button {
                        class: "adm-btn adm-btn-subtle",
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
                    div { class: "adm-modal-footer-right",
                        button {
                            class: "adm-btn adm-btn-subtle",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "adm-btn adm-btn-primary",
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
                                    headers.insert(
                                        "X-ADM-Publish-Draft-On-Complete".into(),
                                        "1".into(),
                                    );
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
