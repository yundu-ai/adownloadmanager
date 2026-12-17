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
            class: "fixed inset-0 z-120 bg-[oklch(0.1_0.005_220/48%)] backdrop-blur-[2px] flex items-center justify-center p-5",
            "data-testid": "power-countdown-modal",
            div { class: "w-full max-w-[430px] max-h-[calc(100vh-44px)] flex flex-col rounded-xl border border-border bg-card text-card-foreground shadow-[0_22px_54px_oklch(0_0_0/28%)] overflow-hidden",
                div { class: "shrink-0 px-4 py-3.5 border-b border-border bg-sidebar flex items-center justify-between gap-3",
                    h3 { class: "m-0 text-[14.5px] font-semibold inline-flex items-center gap-[7px] text-status-danger",
                        IconPower { size: 16 }
                        span { "{sc.power_modal_title}" }
                    }
                    span { class: "px-2 py-0.5 rounded-full bg-danger-soft text-status-danger text-[11px] font-bold", "{action_name}" }
                }
                div { class: "flex-1 min-h-0 overflow-y-auto p-4 flex flex-col items-center text-center gap-3.5",
                    div { class: "relative w-[108px] h-[108px] flex items-center justify-center",
                        svg {
                            width: "108",
                            height: "108",
                            view_box: "0 0 100 100",
                            circle {
                                class: "stroke-muted",
                                cx: "50",
                                cy: "50",
                                r: "{COUNTDOWN_RING_RADIUS}",
                                fill: "none",
                                stroke_width: "7",
                            }
                            circle {
                                class: "stroke-status-danger [stroke-linecap:round] transition-[stroke-dashoffset] duration-200",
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
                        div { class: "absolute inset-0 flex flex-col items-center justify-center",
                            span { class: "text-[28px] font-bold leading-none text-status-danger num", "{countdown.remaining_secs}" }
                            span { class: "text-[11px] text-muted-foreground mt-0.5", "{sc.power_modal_seconds_unit}" }
                        }
                    }

                    div { class: "flex flex-col gap-[5px]",
                        div { class: "text-[15px] font-bold", "{action_name}" }
                        div { class: "text-xs font-semibold text-muted-foreground",
                            "{sc.power_modal_source_prefix} {countdown.source}"
                        }
                        p { class: "m-0 text-[12.5px] text-muted-foreground", "{sc.power_modal_desc}" }
                    }

                    div { class: "w-full h-1.5 rounded-full bg-muted overflow-hidden",
                        div {
                            class: "h-full rounded-full bg-status-danger transition-[width] duration-200",
                            style: "width: {linear_pct}%",
                        }
                    }
                }
                div { class: "shrink-0 px-4 py-3 border-t border-border bg-sidebar flex items-center justify-between gap-2.5",
                    span { class: "text-[11px] text-muted-foreground", "{sc.power_modal_esc_hint}" }
                    button {
                        class: "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-status-danger/80 bg-status-danger text-[oklch(0.99_0_0)] text-[12.5px] font-semibold whitespace-nowrap hover:bg-status-danger/90 disabled:opacity-45 disabled:cursor-not-allowed transition-colors",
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
