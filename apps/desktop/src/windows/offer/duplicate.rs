use adm_ipc::batch_io::normalize_url_for_dedup;
use adm_ipc::{DownloadOfferDto, DuplicateUrlAction, MessageBody};
use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;

use crate::i18n::{localize_status, tr, Language};
use crate::icons::IconAlertTriangle;
use crate::state::DuplicateUrlPending;
use crate::windows::{WindowBridge, WindowHostCommand};

/// Match a pending duplicate-URL prompt against the active Download Offer.
pub fn find_matching_duplicate<'a>(
    offer: &DownloadOfferDto,
    duplicates: &'a [DuplicateUrlPending],
) -> Option<&'a DuplicateUrlPending> {
    let norm = normalize_url_for_dedup(&offer.url);
    duplicates.iter().find(|dup| {
        (offer.browser_download_id.is_some() && dup.browser_download_id == offer.browser_download_id)
            || normalize_url_for_dedup(&dup.url) == norm
    })
}

/// Inline 4-way Duplicate URL decision banner rendered inside the Download Offer window.
pub fn render_inline_duplicate(
    bridge: &WindowBridge,
    desktop_opt: &Option<DesktopContext>,
    dup: DuplicateUrlPending,
    lang: Language,
) -> Element {
    let s = tr(lang);
    let d = s.dialogs;
    let status_lbl = localize_status(lang, &dup.existing_status);
    let buttons = [
        (
            "btn-offer-dup-open",
            "adm-btn adm-btn-primary adm-btn-xs",
            d.duplicate_open_existing,
            DuplicateUrlAction::OpenExisting,
            Some(dup.existing_task_id.clone()),
        ),
        (
            "btn-offer-dup-overwrite",
            "adm-btn adm-btn-subtle adm-btn-xs",
            d.duplicate_overwrite,
            DuplicateUrlAction::OverwriteExisting,
            None,
        ),
        (
            "btn-offer-dup-as-new",
            "adm-btn adm-btn-subtle adm-btn-xs",
            d.duplicate_as_new,
            DuplicateUrlAction::DownloadAsNew,
            None,
        ),
        (
            "btn-offer-dup-cancel",
            "adm-btn adm-btn-subtle adm-btn-xs",
            d.cancel,
            DuplicateUrlAction::Cancel,
            None,
        ),
    ];

    rsx! {
        section { class: "adm-offer-dup-banner", "data-testid": "offer-inline-duplicate",
            div { class: "adm-insp-banner-head",
                IconAlertTriangle { size: 15 }
                strong { "{s.windows.offer_duplicate_banner}" }
            }
            div { class: "adm-insp-kv",
                span { class: "adm-insp-k", "{d.duplicate_existing_label}" }
                span { class: "adm-insp-v", "{dup.existing_filename} · {status_lbl}" }
            }
            div { class: "adm-insp-kv",
                span { class: "adm-insp-k", "{d.duplicate_suggested_label}" }
                span { class: "adm-insp-v num", "{dup.suggested_filename}" }
            }
            div { class: "adm-win-actions",
                for (testid, cls, label, action, select_tid) in buttons {
                    {
                        let b = bridge.clone();
                        let desk = desktop_opt.clone();
                        let pid = dup.pending_id.clone();
                        rsx! {
                            button {
                                key: "{testid}",
                                class: "{cls}",
                                "data-testid": "{testid}",
                                onclick: move |_| {
                                    b.ipc().send_and_refresh_tasks(MessageBody::ResolveDuplicateUrl {
                                        pending_id: pid.clone(),
                                        action,
                                    });
                                    b.send_host(WindowHostCommand::DismissDuplicate(pid.clone()));
                                    if let Some(ref tid) = select_tid {
                                        b.send_host(WindowHostCommand::SelectTaskInMain(tid.clone()));
                                        b.send_host(WindowHostCommand::FocusMainWindow);
                                    }
                                    if let Some(desktop) = desk.as_ref() {
                                        desktop.close();
                                    }
                                },
                                "{label}"
                            }
                        }
                    }
                }
            }
        }
    }
}
