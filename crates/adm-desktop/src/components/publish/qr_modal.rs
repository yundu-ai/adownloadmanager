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
        div { class: "adm-modal-backdrop", "data-testid": "qr-auth-modal",
            div { class: "adm-modal",
                header { class: "adm-modal-header",
                    h3 { "{c.qr_modal_title}" }
                    button {
                        class: "adm-mini-btn",
                        onclick: move |_| state.write().creator.active_qr_auth = None,
                        IconX { size: 14 }
                    }
                }

                div { class: "adm-modal-body",
                    div { class: "adm-creator-badges",
                        span { class: "adm-creator-pill", "{event.adapter.as_str()}" }
                        span {
                            class: match event.state.as_str() {
                                "authenticated" => "adm-creator-pill is-ok",
                                "error" | "timeout" | "unsupported" => "adm-creator-pill is-err",
                                _ => "adm-creator-pill is-warn",
                            },
                            "{event.state}"
                        }
                    }

                    p { class: "adm-overview-desc", "{event.message}" }

                    if img_uri.is_some() || event.qr_text.is_some() {
                        div { class: "adm-qr-box",
                            if let Some(uri) = img_uri {
                                img { class: "adm-qr-img", src: "{uri}", alt: "QR Code" }
                            }
                            if let Some(ref qr_txt) = event.qr_text {
                                pre { class: "adm-qr-pre", "{qr_txt}" }
                            }
                        }
                    }
                }

                footer { class: "adm-modal-footer",
                    if is_active {
                        button {
                            class: "adm-btn adm-btn-subtle",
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
                            class: "adm-btn adm-btn-primary",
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
                        class: "adm-btn adm-btn-subtle",
                        "data-testid": "btn-qr-close",
                        onclick: move |_| state.write().creator.active_qr_auth = None,
                        "{c.qr_btn_close}"
                    }
                }
            }
        }
    }
}
