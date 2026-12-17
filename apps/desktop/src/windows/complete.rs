use adm_ipc::MessageBody;
use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;
use std::path::Path;

use crate::format::format_bytes;
use crate::i18n::tr;
use crate::icons::{
    IconCheckCircle, IconExternalLink, IconFolder, IconFolderOpen, IconGrip, IconShield, IconX,
};
use crate::native_ops::{file_drag_payload, open_file_with_system};
use crate::windows::{use_child_window_state, WindowBridge, WindowKey, WindowShell};

const BIND_DRAG_OUT_JS: &str = r#"
const el = document.getElementById('adm-complete-drag-chip');
if (el && !el.dataset.admDragBound) {
  el.dataset.admDragBound = '1';
  el.addEventListener('dragstart', (ev) => {
    if (!ev.dataTransfer) return;
    ev.dataTransfer.effectAllowed = 'copy';
    const dlUrl = el.dataset.downloadUrl || '';
    const fileUri = el.dataset.fileUri || '';
    const plainPath = el.dataset.plainPath || '';
    if (dlUrl) ev.dataTransfer.setData('DownloadURL', dlUrl);
    if (fileUri) ev.dataTransfer.setData('text/uri-list', fileUri);
    if (plainPath) ev.dataTransfer.setData('text/plain', plainPath);
  });
}
"#;

#[component]
pub fn CompleteWindow(bridge: WindowBridge, task_id: String) -> Element {
    let state = use_child_window_state(&bridge, WindowKey::Complete(task_id.clone()));
    let desktop_opt = use_hook(try_consume_context::<DesktopContext>);
    let ipc = bridge.ipc();
    let mut open_with_error = use_signal(|| Option::<String>::None);

    let is_desktop = desktop_opt.is_some();
    use_effect(move || {
        if is_desktop {
            let _ = dioxus::document::eval(BIND_DRAG_OUT_JS);
        }
    });

    let snap = state.read();
    let lang = snap.ui.language;
    let task_opt = snap.tasks.get(&task_id).cloned();
    drop(snap);

    let s = tr(lang);
    let w = s.windows;
    let insp = s.inspector;

    let Some(task) = task_opt else {
        let desktop_close = desktop_opt.clone();
        return rsx! {
            WindowShell { state, testid: "window-complete",
                div { class: "flex flex-1 flex-col items-center justify-center gap-2.5 p-5 text-center text-muted-foreground",
                    p { "{w.complete_missing}" }
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent",
                        onclick: move |_| {
                            if let Some(ref desktop) = desktop_close {
                                desktop.close();
                            }
                        },
                        "{s.dialogs.close}"
                    }
                }
            }
        };
    };

    let size_bytes = task
        .total_bytes
        .filter(|&b| b > 0)
        .unwrap_or(task.downloaded_bytes);
    let drag_payload = file_drag_payload(Path::new(&task.output_path));
    let checksum_badge = task.checksum_status.as_deref().map(|st| {
        let lower = st.to_ascii_lowercase();
        if lower == "verified" || lower == "ok" || lower == "matched" {
            (
                "inline-flex items-center gap-1 rounded bg-accent-soft px-[7px] py-px text-[11px] font-semibold text-status-success",
                insp.checksum_verified,
            )
        } else if lower == "mismatch" || lower == "failed" {
            (
                "inline-flex items-center gap-1 rounded bg-warning-soft px-[7px] py-px text-[11px] font-semibold text-status-warning",
                insp.checksum_mismatch,
            )
        } else {
            (
                "inline-flex items-center gap-1 rounded bg-muted px-[7px] py-px text-[11px] font-medium text-muted-foreground",
                insp.checksum_computed,
            )
        }
    });

    let tid_open = task.task_id.clone();
    let tid_reveal = task.task_id.clone();
    let path_open_with = task.output_path.clone();
    let ipc_open = ipc.clone();
    let ipc_reveal = ipc.clone();
    let desktop_close = desktop_opt.clone();

    rsx! {
        WindowShell { state, testid: "window-complete",
            header { class: "flex shrink-0 items-center justify-between gap-2.5 border-b border-border bg-sidebar px-3.5 py-3",
                div { class: "flex items-center gap-2.5",
                    span { class: "inline-flex h-[34px] w-[34px] shrink-0 items-center justify-center rounded-full bg-accent-soft text-status-success", IconCheckCircle { size: 18 } }
                    div { class: "flex min-w-0 flex-1 flex-col gap-1",
                        h2 { class: "m-0 flex min-w-0 items-center gap-[7px] text-[14px] font-semibold",
                            span { class: "truncate", title: "{task.filename}", "{task.filename}" }
                        }
                        div { class: "flex flex-wrap items-center gap-1.5 text-[11.5px] text-muted-foreground",
                            span { "{w.complete_title}" }
                            span { class: "inline-flex items-center gap-1 rounded bg-muted px-[7px] py-px text-[11px] font-medium text-muted-foreground num", "{format_bytes(size_bytes)}" }
                            if !task.category.is_empty() {
                                span { class: "inline-flex max-w-full items-center truncate rounded bg-muted px-[7px] py-px text-[11px] font-medium text-foreground", "{task.category}" }
                            }
                            if let Some((badge_cls, badge_txt)) = checksum_badge {
                                span { class: "{badge_cls}", "data-testid": "complete-checksum-badge",
                                    IconShield { size: 11 }
                                    span { "{badge_txt}" }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "flex min-h-0 flex-1 flex-col gap-2.5 overflow-y-auto px-3.5 py-3",
                p { class: "m-0 text-[12.5px] text-muted-foreground", "{w.complete_subtitle}" }

                // File Path & Optional Checksum Value
                section { class: "flex flex-col gap-2 rounded-md border border-border bg-card px-3 py-2.5",
                    div { class: "flex flex-col gap-0.5 text-[11.5px]",
                        span { class: "text-[11px] text-muted-foreground", "{insp.meta_save_path}" }
                        span { class: "break-all text-foreground num", "data-testid": "complete-save-path",
                            "{task.output_path}"
                        }
                    }
                    if let Some(ref hash) = task.actual_checksum.as_deref().filter(|v| !v.is_empty()) {
                        div { class: "flex flex-col gap-0.5 text-[11.5px]",
                            span { class: "text-[11px] text-muted-foreground", "{insp.checksum_actual}" }
                            code { class: "block break-all rounded bg-muted px-[7px] py-[5px] text-[11px] num", "{hash}" }
                        }
                    }
                }

                // Draggable File Handle Chip for dragging completed files into external apps/folders
                div {
                    id: "adm-complete-drag-chip",
                    class: "flex cursor-grab items-center justify-between gap-2 rounded-md border-[1.5px] border-dashed border-primary/55 bg-accent-soft px-[11px] py-[9px] transition-[transform,border-color] duration-150 hover:-translate-y-px hover:border-primary active:cursor-grabbing",
                    draggable: "true",
                    title: "{w.complete_drag_chip_title}",
                    "data-testid": "complete-drag-chip",
                    "data-download-url": "{drag_payload.download_url}",
                    "data-file-uri": "{drag_payload.file_uri}",
                    "data-plain-path": "{drag_payload.plain_path}",
                    div { class: "flex min-w-0 items-center gap-2",
                        IconGrip { size: 14 }
                        span { class: "truncate text-[12.5px] font-semibold", "{drag_payload.filename}" }
                    }
                    span { class: "inline-flex items-center gap-1 rounded bg-accent-soft px-[7px] py-px text-[11px] font-semibold text-status-success", "{w.complete_drag_chip_hint}" }
                }

                if let Some(err) = open_with_error.read().as_ref() {
                    div { class: "rounded bg-danger-soft px-2 py-1.5 text-[11.5px] text-status-danger", "{err}" }
                }
            }

            footer { class: "flex shrink-0 items-center justify-between gap-2 border-t border-border bg-sidebar px-3.5 py-2.5",
                div { class: "flex flex-wrap items-center gap-1.5",
                    button {
                        class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-2.5 text-[12px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
                        "data-testid": "btn-complete-open-file",
                        onclick: move |_| {
                            ipc_open.send(MessageBody::OpenTaskFile {
                                task_id: tid_open.clone(),
                            });
                        },
                        IconFolderOpen { size: 13 }
                        span { "{w.complete_open_file}" }
                    }
                    button {
                        class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12px] font-medium text-foreground transition-colors hover:bg-accent",
                        "data-testid": "btn-complete-open-with",
                        onclick: move |_| {
                            match open_file_with_system(Path::new(&path_open_with)) {
                                Ok(()) => open_with_error.set(None),
                                Err(e) => open_with_error.set(Some(e)),
                            }
                        },
                        IconExternalLink { size: 13 }
                        span { "{w.complete_open_with}" }
                    }
                    button {
                        class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12px] font-medium text-foreground transition-colors hover:bg-accent",
                        "data-testid": "btn-complete-reveal",
                        onclick: move |_| {
                            ipc_reveal.send(MessageBody::RevealTaskInFolder {
                                task_id: tid_reveal.clone(),
                            });
                        },
                        IconFolder { size: 13 }
                        span { "{w.complete_reveal_folder}" }
                    }
                }
                button {
                    class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12px] font-medium text-foreground transition-colors hover:bg-accent",
                    "data-testid": "btn-complete-close",
                    onclick: move |_| {
                        if let Some(ref desktop) = desktop_close {
                            desktop.close();
                        }
                    },
                    IconX { size: 13 }
                    span { "{s.dialogs.close}" }
                }
            }
        }
    }
}
