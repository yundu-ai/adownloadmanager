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
        section { class: "px-[11px] py-2.5 rounded-(--radius) border border-border bg-card flex flex-col gap-2", "data-testid": "inspector-zip-panel",
            div { class: "flex items-center justify-between gap-2",
                span { class: "inline-flex items-center gap-[5px] text-xs font-semibold text-foreground",
                    IconArchive { size: 13 }
                    span { "{s.zip_title}" }
                }
                if let Some(ref list) = *entries.read() {
                    span { class: "text-[11px] text-muted-foreground num", "{list.len()} {s.zip_entries_count}" }
                }
            }

            button {
                class: "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-border bg-card text-foreground text-xs font-medium whitespace-nowrap hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed transition-colors",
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
                div { class: "px-2 py-1.5 rounded-sm bg-danger-soft text-status-danger text-[11.5px]", "{err}" }
            }

            if let Some(ref list) = *entries.read() {
                if list.is_empty() {
                    div { class: "p-2 text-center text-[11.5px] text-muted-foreground", "{s.zip_empty}" }
                } else {
                    div { class: "max-h-[170px] overflow-y-auto border border-border rounded-sm bg-background",
                        for item in list.iter().take(100) {
                            div { key: "zip-{item.path}", class: "flex items-center justify-between gap-2 px-2 py-1 text-[11.5px] border-b border-border last:border-b-0",
                                span { class: "flex-1 min-w-0 truncate", title: "{item.path}",
                                    if item.is_dir { "📁 " } else { "" }
                                    "{item.path}"
                                }
                                span { class: "shrink-0 text-[11px] text-muted-foreground num",
                                    "{format_bytes(item.compressed_size)} → {format_bytes(item.uncompressed_size)}"
                                }
                            }
                        }
                    }
                    if *total_bytes.read() > 0 {
                        div { class: "flex flex-col gap-0.5 text-[11.5px] num",
                            span { class: "text-[11px] text-muted-foreground", "Archive" }
                            span { "{format_bytes(*total_bytes.read())}" }
                        }
                    }
                }
            }
        }
    }
}
