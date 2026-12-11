use adm_ipc::{MessageBody, ZipEntryInfoDto};
use dioxus::prelude::*;
use std::collections::HashMap;

use crate::app::IpcHandle;
use crate::format::format_bytes;
use crate::i18n::{tr, Language};
use crate::icons::IconArchive;

#[component]
pub fn ZipPreviewPanel(
    ipc: IpcHandle,
    task_id: String,
    url: String,
    headers: HashMap<String, String>,
    lang: Language,
) -> Element {
    let mut tracked_task = use_signal(|| task_id.clone());
    let mut loading = use_signal(|| false);
    let mut entries = use_signal(|| Option::<Vec<ZipEntryInfoDto>>::None);
    let mut total_bytes = use_signal(|| 0u64);
    let mut error_msg = use_signal(|| Option::<String>::None);

    if *tracked_task.read() != task_id {
        tracked_task.set(task_id.clone());
        entries.set(None);
        error_msg.set(None);
        loading.set(false);
    }

    let s = tr(lang).inspector;
    let url_req = url.clone();
    let hdrs_req = headers.clone();
    let ipc_req = ipc.clone();

    rsx! {
        section { class: "adm-insp-section", "data-testid": "inspector-zip-panel",
            div { class: "adm-insp-section-head",
                span { class: "adm-insp-section-title",
                    IconArchive { size: 13 }
                    span { "{s.zip_title}" }
                }
                if let Some(ref list) = *entries.read() {
                    span { class: "adm-insp-stat num", "{list.len()} {s.zip_entries_count}" }
                }
            }

            button {
                class: "adm-btn adm-btn-subtle adm-btn-sm",
                "data-testid": "btn-preview-remote-zip",
                disabled: *loading.read() || url.trim().is_empty(),
                onclick: move |_| {
                    let target_url = url_req.clone();
                    let target_headers = hdrs_req.clone();
                    let client = ipc_req.clone();
                    loading.set(true);
                    error_msg.set(None);
                    spawn(async move {
                        let resp = client
                            .request(MessageBody::PreviewRemoteZip {
                                url: target_url,
                                headers: target_headers,
                                proxy_override: None,
                            })
                            .await;
                        loading.set(false);
                        match resp {
                            Ok(MessageBody::RemoteZipPreviewResult {
                                total_bytes: tb,
                                entries: list,
                                ..
                            }) => {
                                total_bytes.set(tb);
                                entries.set(Some(list));
                            }
                            Ok(MessageBody::Error { message, .. }) => {
                                error_msg.set(Some(message));
                            }
                            Err(e) => error_msg.set(Some(e)),
                            _ => {}
                        }
                    });
                },
                if *loading.read() { "{s.zip_loading}" } else { "{s.zip_preview_btn}" }
            }

            if let Some(err) = error_msg.read().as_ref() {
                div { class: "adm-inline-error", "{err}" }
            }

            if let Some(ref list) = *entries.read() {
                if list.is_empty() {
                    div { class: "adm-insp-empty", "{s.zip_empty}" }
                } else {
                    div { class: "adm-zip-list",
                        for item in list.iter().take(100) {
                            div { key: "zip-{item.path}", class: "adm-zip-row",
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
                    if *total_bytes.read() > 0 {
                        div { class: "adm-insp-kv num",
                            span { class: "adm-insp-k", "Archive" }
                            span { "{format_bytes(*total_bytes.read())}" }
                        }
                    }
                }
            }
        }
    }
}
