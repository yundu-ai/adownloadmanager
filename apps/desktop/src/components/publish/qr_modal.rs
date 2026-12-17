use adm_ipc::{MessageBody, PublishAccountAuthEvent, StartPublishAccountLoginRequest};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::IconX;
use crate::state::creator::load_qr_image_data_uri;
use crate::state::DesktopState;

#[component]
pub fn QrAuthModal(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    event: PublishAccountAuthEvent,
) -> Element {
    let lang = state.read().ui.language;
    let c = tr(lang).creator;

    let img_uri = event
        .qr_image_path
        .as_deref()
        .and_then(load_qr_image_data_uri);
    let is_active = event.state == "qr_ready" || event.state == "polling";
    let can_retry = matches!(event.state.as_str(), "timeout" | "cancelled" | "error");

    let session_id = event.session_id.clone();
    let acc_id = event.account_id.clone();
    let adapter = event.adapter;
    let ipc_cancel = ipc.clone();
    let ipc_retry = ipc.clone();

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "qr-auth-modal",
            div { class: "flex max-h-[calc(100vh-44px)] w-full max-w-[500px] flex-col overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl",
                header { class: "flex shrink-0 items-center justify-between gap-3 border-b border-border bg-sidebar px-4 py-3.5",
                    h3 { class: "m-0 text-[14.5px] font-semibold", "{c.qr_modal_title}" }
                    button {
                        class: "inline-flex h-[26px] w-[26px] items-center justify-center rounded-md border border-border bg-card p-0 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-45",
                        onclick: move |_| state.write().creator.active_qr_auth = None,
                        IconX { size: 14 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    div { class: "flex flex-wrap items-center gap-1.5",
                        span { class: "inline-flex items-center gap-1 rounded-full border border-border bg-muted px-2 py-0.5 text-[11px] text-foreground", "{event.adapter.as_str()}" }
                        span {
                            class: match event.state.as_str() {
                                "authenticated" => "inline-flex items-center gap-1 rounded-full border border-status-ok/45 bg-accent-soft px-2 py-0.5 text-[11px] text-status-ok",
                                "error" | "timeout" | "unsupported" => "inline-flex items-center gap-1 rounded-full border border-status-danger/45 bg-danger-soft px-2 py-0.5 text-[11px] text-status-danger",
                                _ => "inline-flex items-center gap-1 rounded-full border border-status-warn/45 bg-warning-soft px-2 py-0.5 text-[11px] text-status-warn",
                            },
                            "{event.state}"
                        }
                    }

                    p { class: "m-0 text-xs text-muted-foreground", "{event.message}" }

                    if img_uri.is_some() || event.qr_text.is_some() {
                        div { class: "flex flex-col items-center gap-2.5 rounded-lg border border-dashed border-border p-3",
                            if let Some(uri) = img_uri {
                                img { class: "max-h-[220px] max-w-[220px] rounded-md bg-white p-1.5", src: "{uri}", alt: "QR Code" }
                            }
                            if let Some(ref qr_txt) = event.qr_text {
                                pre { class: "m-0 max-h-[220px] max-w-full overflow-auto whitespace-pre font-mono text-[10px] leading-[1.05]", "{qr_txt}" }
                            }
                        }
                    }
                }

                footer { class: "flex shrink-0 items-center justify-between gap-2.5 border-t border-border bg-sidebar px-4 py-3",
                    if is_active {
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-qr-cancel",
                            onclick: move |_| {
                                ipc_cancel.send(MessageBody::CancelPublishAccountLogin {
                                    session_id: session_id.clone(),
                                });
                                state.write().creator.active_qr_auth = None;
                            },
                            "{c.qr_btn_cancel}"
                        }
                    }
                    if can_retry {
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-qr-retry",
                            onclick: move |_| {
                                ipc_retry.send(MessageBody::StartPublishAccountLogin(
                                    StartPublishAccountLoginRequest {
                                        account_id: acc_id.clone(),
                                        adapter,
                                    },
                                ));
                            },
                            "{c.qr_btn_retry}"
                        }
                    }
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        "data-testid": "btn-qr-close",
                        onclick: move |_| state.write().creator.active_qr_auth = None,
                        "{c.qr_btn_close}"
                    }
                }
            }
        }
    }
}
