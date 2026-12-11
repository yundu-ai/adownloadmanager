use dioxus::prelude::*;

use crate::format::{format_bytes, format_duration};
use crate::i18n::{tr, Language};
use crate::state::{ActiveView, DesktopState};

#[component]
pub fn QuotaMiniGauge(
    mut state: Signal<DesktopState>,
    collapsed: bool,
    lang: Language,
) -> Element {
    let s = &tr(lang).sidebar;
    let quota = state.read().quota.clone();

    if collapsed {
        return rsx! {};
    }

    let Some(q) = quota else {
        return rsx! {
            button {
                class: "adm-quota-card",
                "data-testid": "quota-mini-gauge",
                onclick: move |_| {
                    state.write().ui.active_view = ActiveView::Scheduler;
                },
                div { class: "adm-quota-header",
                    span { "{s.quota_title}" }
                    span { class: "num", "{s.quota_disabled}" }
                }
                div { class: "adm-quota-bar",
                    div { class: "adm-quota-fill", style: "width: 0%" }
                }
            }
        };
    };

    let pct = (q.usage_ratio() * 100.0).round() as u64;
    let fill_class = if !q.enabled {
        "adm-quota-fill"
    } else if pct >= 95 || q.has_paused_tasks() {
        "adm-quota-fill is-full"
    } else if pct >= 75 {
        "adm-quota-fill is-warning"
    } else {
        "adm-quota-fill"
    };

    let usage_label = if q.enabled {
        format!("{} / {}", format_bytes(q.used_bytes), format_bytes(q.limit_bytes))
    } else {
        s.quota_disabled.to_string()
    };

    rsx! {
        button {
            class: "adm-quota-card",
            "data-testid": "quota-mini-gauge",
            onclick: move |_| {
                state.write().ui.active_view = ActiveView::Scheduler;
            },
            div { class: "adm-quota-header",
                span { "{s.quota_title}" }
                if q.has_paused_tasks() {
                    span { class: "adm-pill-warn", "data-testid": "quota-paused-pill",
                        "{s.quota_paused_pill} ({q.quota_paused_task_ids.len()})"
                    }
                } else if q.enabled {
                    span { class: "num", "{pct}%" }
                }
            }
            div { class: "adm-quota-bar",
                div {
                    class: "{fill_class}",
                    style: if q.enabled { format!("width: {pct}%") } else { "width: 0%".to_string() },
                }
            }
            div { class: "adm-quota-sub",
                span { class: "num", "{usage_label}" }
                if q.enabled && q.reset_in_secs > 0 {
                    span { class: "num", "{s.quota_reset_prefix} {format_duration(q.reset_in_secs)}" }
                }
            }
        }
    }
}
