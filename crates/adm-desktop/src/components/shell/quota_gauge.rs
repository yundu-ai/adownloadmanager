use dioxus::prelude::*;

use crate::components::scheduler::helpers::{
    format_quota_reset_countdown, format_quota_usage_percent, quota_usage_pct_u64,
};
use crate::format::format_bytes;
use crate::i18n::{tr, Language};
use crate::icons::IconGauge;
use crate::state::{DesktopState, SchedulerTab};

#[component]
pub fn QuotaMiniGauge(
    mut state: Signal<DesktopState>,
    collapsed: bool,
    lang: Language,
) -> Element {
    let all_s = tr(lang);
    let s = &all_s.sidebar;
    let sc = all_s.scheduler;
    let quota = state.read().quota.clone();

    if collapsed {
        let tooltip = match quota {
            Some(ref q) if q.enabled => format!(
                "{}: {} ({} / {}) · {} {}",
                s.quota_title,
                format_quota_usage_percent(q.used_bytes, q.limit_bytes, true),
                format_bytes(q.used_bytes),
                format_bytes(q.limit_bytes),
                s.quota_reset_prefix,
                format_quota_reset_countdown(true, q.reset_in_secs, lang),
            ),
            _ => format!("{} — {}", s.quota_title, sc.quota_gauge_click_hint),
        };
        return rsx! {
            button {
                class: "adm-nav-item",
                "data-testid": "quota-mini-gauge",
                title: "{tooltip}",
                onclick: move |_| {
                    state.write().open_scheduler_tab(SchedulerTab::Quota);
                },
                span { class: "adm-nav-icon", IconGauge { size: 16 } }
            }
        };
    }

    let Some(q) = quota else {
        let tooltip = format!("{} — {}", s.quota_disabled, sc.quota_gauge_click_hint);
        return rsx! {
            button {
                class: "adm-quota-card",
                "data-testid": "quota-mini-gauge",
                title: "{tooltip}",
                onclick: move |_| {
                    state.write().open_scheduler_tab(SchedulerTab::Quota);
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

    let pct = quota_usage_pct_u64(q.used_bytes, q.limit_bytes, q.enabled);
    let pct_str = format_quota_usage_percent(q.used_bytes, q.limit_bytes, q.enabled);
    let reset_str = format_quota_reset_countdown(q.enabled, q.reset_in_secs, lang);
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
        format!(
            "{} / {}",
            format_bytes(q.used_bytes),
            format_bytes(q.limit_bytes)
        )
    } else {
        s.quota_disabled.to_string()
    };

    let tooltip = if q.enabled {
        format!(
            "{}: {} ({}) · {}: {} · {}",
            s.quota_title, pct_str, usage_label, s.quota_reset_prefix, reset_str, sc.quota_gauge_click_hint
        )
    } else {
        format!("{} ({}) · {}", s.quota_title, s.quota_disabled, sc.quota_gauge_click_hint)
    };

    rsx! {
        button {
            class: "adm-quota-card",
            "data-testid": "quota-mini-gauge",
            title: "{tooltip}",
            onclick: move |_| {
                state.write().open_scheduler_tab(SchedulerTab::Quota);
            },
            div { class: "adm-quota-header",
                span { "{s.quota_title}" }
                if q.has_paused_tasks() {
                    span { class: "adm-pill-warn", "data-testid": "quota-paused-pill",
                        "{s.quota_paused_pill} ({q.quota_paused_task_ids.len()}) · {pct_str}"
                    }
                } else if q.enabled {
                    span { class: "num", "{pct_str}" }
                } else {
                    span { class: "num", "{s.quota_disabled}" }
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
                if q.enabled {
                    span { class: "num", "{s.quota_reset_prefix} {reset_str}" }
                }
            }
        }
    }
}
