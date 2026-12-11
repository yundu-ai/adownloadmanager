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
                div { class: "adm-win-empty",
                    p { "{w.complete_missing}" }
                    button {
                        class: "adm-btn adm-btn-subtle",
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
            ("adm-badge-ok", insp.checksum_verified)
        } else if lower == "mismatch" || lower == "failed" {
            ("adm-badge-warn", insp.checksum_mismatch)
        } else {
            ("adm-badge-muted", insp.checksum_computed)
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
            header { class: "adm-win-header",
                div { class: "adm-complete-banner",
                    span { class: "adm-complete-icon", IconCheckCircle { size: 18 } }
                    div { class: "adm-win-header-main",
                        h2 { class: "adm-win-title",
                            span { class: "adm-win-filename", title: "{task.filename}", "{task.filename}" }
                        }
                        div { class: "adm-win-subrow",
                            span { "{w.complete_title}" }
                            span { class: "adm-badge-muted num", "{format_bytes(size_bytes)}" }
                            if !task.category.is_empty() {
                                span { class: "adm-cat-pill", "{task.category}" }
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

            div { class: "adm-win-body",
                p { class: "adm-modal-desc", "{w.complete_subtitle}" }

                // File Path & Optional Checksum Value
                section { class: "adm-win-card",
                    div { class: "adm-insp-kv",
                        span { class: "adm-insp-k", "{insp.meta_save_path}" }
                        span { class: "adm-insp-v adm-break-all num", "data-testid": "complete-save-path",
                            "{task.output_path}"
                        }
                    }
                    if let Some(ref hash) = task.actual_checksum.as_deref().filter(|v| !v.is_empty()) {
                        div { class: "adm-insp-kv",
                            span { class: "adm-insp-k", "{insp.checksum_actual}" }
                            code { class: "adm-insp-code num", "{hash}" }
                        }
                    }
                }

                // Draggable File Handle Chip for dragging completed files into external apps/folders
                div {
                    id: "adm-complete-drag-chip",
                    class: "adm-drag-file-chip",
                    draggable: "true",
                    title: "{w.complete_drag_chip_title}",
                    "data-testid": "complete-drag-chip",
                    "data-download-url": "{drag_payload.download_url}",
                    "data-file-uri": "{drag_payload.file_uri}",
                    "data-plain-path": "{drag_payload.plain_path}",
                    div { class: "adm-drag-file-left",
                        IconGrip { size: 14 }
                        span { class: "adm-drag-file-name", "{drag_payload.filename}" }
                    }
                    span { class: "adm-badge-ok", "{w.complete_drag_chip_hint}" }
                }

                if let Some(err) = open_with_error.read().as_ref() {
                    div { class: "adm-inline-error", "{err}" }
                }
            }

            footer { class: "adm-win-footer",
                div { class: "adm-win-actions",
                    button {
                        class: "adm-btn adm-btn-primary adm-btn-sm",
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
                        class: "adm-btn adm-btn-subtle adm-btn-sm",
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
                        class: "adm-btn adm-btn-subtle adm-btn-sm",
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
                    class: "adm-btn adm-btn-subtle adm-btn-sm",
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
