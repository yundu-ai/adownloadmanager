pub mod duplicate;

pub use duplicate::find_matching_duplicate;

use adm_ipc::{ConflictPolicy, MessageBody, OfferAction};
use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use crate::components::inspector::zip_preview_panel::ZipPreviewPanel;
use crate::format::format_bytes;
use crate::i18n::tr;
use crate::icons::{IconArchive, IconArrowDown, IconCopy, IconFolderOpen, IconX};
use crate::window_ops::{pick_directory, write_clipboard_text};
use crate::windows::offer::duplicate::render_inline_duplicate;
use crate::windows::{use_child_window_state, WindowBridge, WindowKey, WindowShell};

pub fn is_zip_offer(filename: &str, url: &str) -> bool {
    if filename.trim().to_ascii_lowercase().ends_with(".zip") {
        return true;
    }
    url::Url::parse(url.trim())
        .ok()
        .map(|u| u.path().to_ascii_lowercase().ends_with(".zip"))
        .unwrap_or(false)
}

pub fn prefetch_progress_pct(prefetched: u64, file_size: Option<u64>, max_mb: u64) -> f64 {
    let cap_bytes = max_mb.max(1).saturating_mul(1024 * 1024);
    let denom = match file_size {
        Some(sz) if sz > 0 => sz.min(cap_bytes),
        _ => cap_bytes,
    }
    .max(1);
    ((prefetched as f64 / denom as f64) * 100.0).clamp(0.0, 100.0)
}

#[derive(Clone, Default)]
struct OfferFormDraft {
    filename: String,
    category: String,
    save_dir: String,
    queue_id: String,
    conflict_policy: ConflictPolicy,
    description: String,
    expected_checksum: String,
    open_publish_on_complete: bool,
}

#[component]
pub fn OfferWindow(bridge: WindowBridge, offer_id: String) -> Element {
    let state = use_child_window_state(&bridge, WindowKey::Offer(offer_id.clone()));
    let desktop_opt = use_hook(try_consume_context::<DesktopContext>);
    let ipc = bridge.ipc();

    let mut initialized = use_signal(|| false);
    let mut had_offer = use_signal(|| false);
    let mut draft = use_signal(OfferFormDraft::default);
    let mut show_zip_preview = use_signal(|| false);
    let mut copied_url = use_signal(|| false);

    // Lightly poll `ListPendingOffers` while background prefetch is actively filling the buffer.
    let ipc_poll = ipc.clone();
    let oid_poll = offer_id.clone();
    let is_desktop = desktop_opt.is_some();
    use_hook(move || {
        if is_desktop {
            spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    let is_prefetching = state
                        .read()
                        .pending_offers
                        .iter()
                        .find(|o| o.offer_id == oid_poll)
                        .and_then(|o| o.prefetch_status.as_deref())
                        .is_some_and(|st_str| st_str.eq_ignore_ascii_case("prefetching"));
                    if is_prefetching {
                        ipc_poll.send(MessageBody::ListPendingOffers);
                    }
                }
            });
        }
    });

    let snap = state.read();
    let lang = snap.ui.language;
    let offer_opt = snap
        .pending_offers
        .iter()
        .find(|o| o.offer_id == offer_id)
        .cloned();
    let matching_dup = offer_opt
        .as_ref()
        .and_then(|o| find_matching_duplicate(o, &snap.pending_duplicates))
        .cloned();
    let categories = snap.categories.clone();
    let queues = snap.queues.clone();
    let prefetch_max_mb = snap.settings.offer_prefetch_max_mb;
    drop(snap);

    if let Some(ref offer) = offer_opt {
        if !*had_offer.read() {
            had_offer.set(true);
        }
        if !*initialized.read() {
            initialized.set(true);
            draft.set(OfferFormDraft {
                filename: offer.filename.clone(),
                category: offer.category.clone(),
                save_dir: offer.save_dir.clone(),
                queue_id: offer.queue_id.clone(),
                conflict_policy: offer.conflict_policy,
                description: String::new(),
                expected_checksum: String::new(),
                open_publish_on_complete: false,
            });
        }
    } else if *had_offer.read() {
        if let Some(ref desktop) = desktop_opt {
            desktop.close();
        }
    }

    let s = tr(lang);
    let w = s.windows;
    let d = s.dialogs;

    let Some(offer) = offer_opt else {
        let desktop_close = desktop_opt.clone();
        return rsx! {
            WindowShell { state, testid: "window-offer",
                div { class: "adm-win-empty",
                    p { "{w.offer_missing}" }
                    button {
                        class: "adm-btn adm-btn-subtle",
                        onclick: move |_| {
                            if let Some(ref desktop) = desktop_close {
                                desktop.close();
                            }
                        },
                        "{d.close}"
                    }
                }
            }
        };
    };

    let form = draft.read().clone();
    let size_label = offer
        .file_size
        .map(format_bytes)
        .unwrap_or_else(|| w.offer_size_unknown.to_string());
    let (resume_cls, resume_label) = match offer.supports_range {
        Some(true) => ("adm-badge-ok", w.offer_resumable_yes),
        Some(false) => ("adm-badge-warn", w.offer_resumable_no),
        None => ("adm-badge-muted", w.offer_resumable_unknown),
    };
    let show_prefetch = offer.prefetch_status.is_some() || offer.prefetched_bytes > 0;
    let prefetch_raw = offer.prefetch_status.as_deref().unwrap_or("prefetching");
    let prefetch_label = match prefetch_raw.to_ascii_lowercase().as_str() {
        "buffered" => w.offer_prefetch_buffered,
        "completed" => w.offer_prefetch_completed,
        "failed" => w.offer_prefetch_failed,
        _ => w.offer_prefetch_prefetching,
    };
    let prefetch_failed = prefetch_raw.eq_ignore_ascii_case("failed");
    let prefetch_width = format!(
        "{:.1}%",
        prefetch_progress_pct(offer.prefetched_bytes, offer.file_size, prefetch_max_mb)
    );
    let zip_capable = is_zip_offer(&form.filename, &offer.url);
    let conflict_str = conflict_to_str(form.conflict_policy);
    let url_copy = offer.url.clone();
    let cats_for_change = categories.clone();

    let oid_start = offer.offer_id.clone();
    let oid_later = offer.offer_id.clone();
    let oid_reject = offer.offer_id.clone();
    let ipc_start = ipc.clone();
    let ipc_later = ipc.clone();
    let ipc_reject = ipc.clone();
    let desk_start = desktop_opt.clone();
    let desk_later = desktop_opt.clone();
    let desk_reject = desktop_opt.clone();

    rsx! {
        WindowShell { state, testid: "window-offer",
            header { class: "adm-win-header",
                div { class: "adm-win-header-main",
                    h2 { class: "adm-win-title",
                        IconArrowDown { size: 15 }
                        span { class: "adm-win-filename", "{w.offer_title}" }
                    }
                    div { class: "adm-win-subrow",
                        span { class: "adm-badge-muted num", "data-testid": "offer-file-size", "{size_label}" }
                        span { class: "{resume_cls}", "data-testid": "offer-resumable-badge", "{resume_label}" }
                        if !offer.method.is_empty() {
                            span { class: "adm-badge-muted num", "{offer.method}" }
                        }
                    }
                }
            }

            div { class: "adm-win-body",
                if let Some(dup) = matching_dup {
                    {render_inline_duplicate(&bridge, &desktop_opt, dup, lang)}
                }

                div { class: "adm-offer-url-box", "data-testid": "offer-url-box",
                    span { class: "num", "{offer.url}" }
                    button {
                        class: "adm-mini-btn",
                        title: "{s.context_menu.copy_url}",
                        onclick: move |_| {
                            if write_clipboard_text(&url_copy) {
                                copied_url.set(true);
                            }
                        },
                        IconCopy { size: 12 }
                    }
                }
                if *copied_url.read() {
                    span { class: "adm-copy-ok", "{s.inspector.copy_done}" }
                }

                if show_prefetch {
                    div {
                        class: if prefetch_failed { "adm-prefetch-box is-failed" } else { "adm-prefetch-box" },
                        "data-testid": "offer-prefetch-box",
                        div { class: "adm-form-row-between",
                            span { class: "adm-insp-section-title", "{w.offer_prefetch_label}" }
                            span { class: "num", "{prefetch_label} · {format_bytes(offer.prefetched_bytes)}" }
                        }
                        div { class: "adm-prefetch-track",
                            div { class: "adm-prefetch-fill", style: "width: {prefetch_width};" }
                        }
                    }
                }

                if zip_capable {
                    div { class: "adm-win-card", "data-testid": "offer-zip-section",
                        div { class: "adm-form-row-between",
                            span { class: "adm-insp-section-title",
                                IconArchive { size: 13 }
                                span { "{s.inspector.zip_title}" }
                            }
                            button {
                                class: "adm-btn adm-btn-subtle adm-btn-xs",
                                "data-testid": "btn-offer-preview-zip",
                                onclick: move |_| {
                                    let next = !*show_zip_preview.read();
                                    show_zip_preview.set(next);
                                },
                                "{d.preview_zip_btn}"
                            }
                        }
                        if *show_zip_preview.read() {
                            ZipPreviewPanel {
                                ipc: ipc.clone(),
                                task_id: offer.offer_id.clone(),
                                url: offer.url.clone(),
                                headers: HashMap::new(),
                                lang,
                            }
                        }
                    }
                }

                div { class: "adm-field",
                    label { class: "adm-label", "{d.filename_label}" }
                    input {
                        class: "adm-input",
                        r#type: "text",
                        "data-testid": "offer-input-filename",
                        value: "{form.filename}",
                        oninput: move |evt| draft.write().filename = evt.value(),
                    }
                }

                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{d.category_label}" }
                        select {
                            class: "adm-select",
                            "data-testid": "offer-select-category",
                            value: "{form.category}",
                            onchange: move |evt| {
                                let chosen = evt.value();
                                let mut d_mut = draft.write();
                                d_mut.category = chosen.clone();
                                if let Some(rule) = cats_for_change.iter().find(|c| c.name == chosen) {
                                    if !rule.save_dir.trim().is_empty() {
                                        d_mut.save_dir = rule.save_dir.clone();
                                    }
                                }
                            },
                            option { value: "", "{d.category_auto}" }
                            for cat in categories.iter() {
                                option { key: "off-cat-{cat.id}", value: "{cat.name}", "{cat.name}" }
                            }
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{d.queue_label}" }
                        select {
                            class: "adm-select",
                            "data-testid": "offer-select-queue",
                            value: "{form.queue_id}",
                            onchange: move |evt| draft.write().queue_id = evt.value(),
                            for q in queues.iter() {
                                option { key: "off-q-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                            }
                        }
                    }
                }

                div { class: "adm-field",
                    label { class: "adm-label", "{d.save_dir_label}" }
                    div { class: "adm-input-row",
                        input {
                            class: "adm-input",
                            r#type: "text",
                            "data-testid": "offer-input-save-dir",
                            value: "{form.save_dir}",
                            oninput: move |evt| draft.write().save_dir = evt.value(),
                        }
                        button {
                            class: "adm-btn adm-btn-subtle adm-btn-sm",
                            onclick: move |_| {
                                let cur = draft.read().save_dir.clone();
                                let init = (!cur.trim().is_empty()).then(|| Path::new(cur.as_str()));
                                if let Some(picked) = pick_directory(init) {
                                    draft.write().save_dir = picked.display().to_string();
                                }
                            },
                            IconFolderOpen { size: 13 }
                            span { "{d.browse}" }
                        }
                    }
                }

                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{w.offer_conflict_label}" }
                        select {
                            class: "adm-select",
                            "data-testid": "offer-select-conflict",
                            value: "{conflict_str}",
                            onchange: move |evt| draft.write().conflict_policy = str_to_conflict(&evt.value()),
                            option { value: "auto_rename", "{w.offer_conflict_auto_rename}" }
                            option { value: "overwrite", "{w.offer_conflict_overwrite}" }
                            option { value: "skip", "{w.offer_conflict_skip}" }
                            option { value: "ask", "{w.offer_conflict_ask}" }
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{d.expected_checksum_label}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            placeholder: "sha256:...",
                            value: "{form.expected_checksum}",
                            oninput: move |evt| draft.write().expected_checksum = evt.value(),
                        }
                    }
                }

                div { class: "adm-field",
                    label { class: "adm-label", "{d.description_label}" }
                    input {
                        class: "adm-input",
                        r#type: "text",
                        value: "{form.description}",
                        oninput: move |evt| draft.write().description = evt.value(),
                    }
                }
                label { class: "adm-check-row",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-open-publish-draft",
                        checked: form.open_publish_on_complete,
                        onchange: move |evt| draft.write().open_publish_on_complete = evt.checked(),
                    }
                    span { "{s.creator.chk_open_publish_on_complete}" }
                }
            }

            footer { class: "adm-win-footer",
                button {
                    class: "adm-btn adm-btn-subtle",
                    "data-testid": "btn-offer-cancel",
                    onclick: move |_| {
                        submit_offer(&ipc_reject, &desk_reject, &oid_reject, OfferAction::Reject, &draft.read());
                    },
                    IconX { size: 13 }
                    span { "{d.cancel}" }
                }
                div { class: "adm-win-actions",
                    button {
                        class: "adm-btn adm-btn-subtle",
                        "data-testid": "btn-offer-later",
                        onclick: move |_| {
                            submit_offer(&ipc_later, &desk_later, &oid_later, OfferAction::DownloadLater, &draft.read());
                        },
                        "{d.download_later}"
                    }
                    button {
                        class: "adm-btn adm-btn-primary",
                        "data-testid": "btn-offer-start-now",
                        onclick: move |_| {
                            submit_offer(&ipc_start, &desk_start, &oid_start, OfferAction::StartNow, &draft.read());
                        },
                        "{d.start_now}"
                    }
                }
            }
        }
    }
}

fn submit_offer(
    ipc: &crate::app::IpcHandle,
    desktop_opt: &Option<DesktopContext>,
    offer_id: &str,
    action: OfferAction,
    form: &OfferFormDraft,
) {
    let opt = |raw: &str| (!raw.trim().is_empty()).then(|| raw.trim().to_string());
    let body = MessageBody::RespondDownloadOffer {
        offer_id: offer_id.to_string(),
        action,
        filename: opt(&form.filename),
        category: opt(&form.category),
        save_dir: opt(&form.save_dir),
        queue_id: opt(&form.queue_id),
        conflict_policy: Some(form.conflict_policy),
        description: opt(&form.description),
        expected_checksum: opt(&form.expected_checksum),
    };
    if form.open_publish_on_complete && action != OfferAction::Reject {
        let ipc_req = ipc.clone();
        spawn(async move {
            if let Ok(MessageBody::DownloadDecision {
                task_id: Some(tid), ..
            }) = ipc_req.request(body).await
            {
                ipc_req.send(MessageBody::SetTaskPublishDraftOnComplete {
                    task_id: tid,
                    enabled: true,
                });
                ipc_req.send(MessageBody::ListTasks);
            }
        });
    } else {
        ipc.send_and_refresh_tasks(body);
    }
    if let Some(desktop) = desktop_opt.as_ref() {
        desktop.close();
    }
}

fn conflict_to_str(policy: ConflictPolicy) -> &'static str {
    match policy {
        ConflictPolicy::AutoRename => "auto_rename",
        ConflictPolicy::Overwrite => "overwrite",
        ConflictPolicy::Skip => "skip",
        ConflictPolicy::Ask => "ask",
    }
}

fn str_to_conflict(raw: &str) -> ConflictPolicy {
    match raw {
        "overwrite" => ConflictPolicy::Overwrite,
        "skip" => ConflictPolicy::Skip,
        "ask" => ConflictPolicy::Ask,
        _ => ConflictPolicy::AutoRename,
    }
}
