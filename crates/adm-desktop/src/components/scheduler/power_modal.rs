use adm_ipc::MessageBody;
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::scheduler::helpers::power_action_label;
use crate::i18n::tr;
use crate::icons::{IconPower, IconX};
use crate::state::DesktopState;

const COUNTDOWN_RING_RADIUS: f64 = 42.0;
const COUNTDOWN_BASE_SECS: f64 = 60.0;

#[component]
pub fn PowerCountdownModal(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let Some(countdown) = snap.power_countdown.clone() else {
        return rsx! {};
    };
    drop(snap);

    let sc = tr(lang).scheduler;
    let action_name = power_action_label(countdown.action, lang);
    let ratio = (countdown.remaining_secs as f64 / COUNTDOWN_BASE_SECS).clamp(0.0, 1.0);
    let circumference = 2.0 * std::f64::consts::PI * COUNTDOWN_RING_RADIUS;
    let dash_offset = circumference * (1.0 - ratio);
    let linear_pct = (ratio * 100.0).round() as u64;

    let cid = countdown.countdown_id.clone();

    rsx! {
        div {
            class: "adm-modal-backdrop is-power-modal",
            "data-testid": "power-countdown-modal",
            div { class: "adm-modal adm-power-modal",
                div { class: "adm-modal-header",
                    h3 { class: "adm-modal-title is-danger",
                        IconPower { size: 16 }
                        span { "{sc.power_modal_title}" }
                    }
                    span { class: "adm-power-action-badge", "{action_name}" }
                }
                div { class: "adm-modal-body adm-power-modal-body",
                    div { class: "adm-power-ring-wrap",
                        svg {
                            class: "adm-power-ring",
                            width: "108",
                            height: "108",
                            view_box: "0 0 100 100",
                            circle {
                                class: "adm-power-ring-bg",
                                cx: "50",
                                cy: "50",
                                r: "{COUNTDOWN_RING_RADIUS}",
                                fill: "none",
                                stroke_width: "7",
                            }
                            circle {
                                class: "adm-power-ring-fg",
                                cx: "50",
                                cy: "50",
                                r: "{COUNTDOWN_RING_RADIUS}",
                                fill: "none",
                                stroke_width: "7",
                                stroke_dasharray: "{circumference:.2}",
                                stroke_dashoffset: "{dash_offset:.2}",
                                transform: "rotate(-90 50 50)",
                            }
                        }
                        div { class: "adm-power-ring-center",
                            span { class: "adm-power-secs num", "{countdown.remaining_secs}" }
                            span { class: "adm-power-unit", "{sc.power_modal_seconds_unit}" }
                        }
                    }

                    div { class: "adm-power-meta",
                        div { class: "adm-power-action-heading", "{action_name}" }
                        div { class: "adm-power-source",
                            "{sc.power_modal_source_prefix} {countdown.source}"
                        }
                        p { class: "adm-modal-desc", "{sc.power_modal_desc}" }
                    }

                    div { class: "adm-quota-bar",
                        div {
                            class: "adm-quota-fill is-full",
                            style: "width: {linear_pct}%",
                        }
                    }
                }
                div { class: "adm-modal-footer",
                    span { class: "adm-field-hint", "{sc.power_modal_esc_hint}" }
                    button {
                        class: "adm-btn adm-btn-danger",
                        "data-testid": "btn-cancel-power-action",
                        onclick: move |_| {
                            ipc.send(MessageBody::CancelPowerAction {
                                countdown_id: cid.clone(),
                            });
                            state.write().power_countdown = None;
                        },
                        IconX { size: 14 }
                        span { "{sc.power_modal_cancel_btn}" }
                    }
                }
            }
        }
    }
}
