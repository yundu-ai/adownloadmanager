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
                class: "flex items-center justify-center p-1.5 w-full min-h-8 border-0 rounded-(--radius) bg-transparent text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground transition-colors",
                "data-testid": "quota-mini-gauge",
                title: "{tooltip}",
                onclick: move |_| {
                    state.write().open_scheduler_tab(SchedulerTab::Quota);
                },
                span { class: "inline-flex items-center justify-center shrink-0 opacity-90", IconGauge { size: 16 } }
            }
        };
    }

    let Some(q) = quota else {
        let tooltip = format!("{} — {}", s.quota_disabled, sc.quota_gauge_click_hint);
        return rsx! {
            button {
                class: "w-full text-left px-2.5 py-[9px] rounded-(--radius) border border-border bg-card flex flex-col gap-1.5 hover:border-primary hover:bg-accent transition-colors",
                "data-testid": "quota-mini-gauge",
                title: "{tooltip}",
                onclick: move |_| {
                    state.write().open_scheduler_tab(SchedulerTab::Quota);
                },
                div { class: "flex items-center justify-between flex-wrap gap-[5px] text-[11.5px] font-semibold",
                    span { "{s.quota_title}" }
                    span { class: "num", "{s.quota_disabled}" }
                }
                div { class: "h-1.5 rounded-full bg-muted overflow-hidden",
                    div { class: "h-full rounded-full bg-primary transition-[width] duration-200", style: "width: 0%" }
                }
            }
        };
    };

    let pct = quota_usage_pct_u64(q.used_bytes, q.limit_bytes, q.enabled);
    let pct_str = format_quota_usage_percent(q.used_bytes, q.limit_bytes, q.enabled);
    let reset_str = format_quota_reset_countdown(q.enabled, q.reset_in_secs, lang);
    let fill_class = if !q.enabled {
        "h-full rounded-full bg-primary transition-[width] duration-200"
    } else if pct >= 95 || q.has_paused_tasks() {
        "h-full rounded-full bg-status-danger transition-[width] duration-200"
    } else if pct >= 75 {
        "h-full rounded-full bg-status-warning transition-[width] duration-200"
    } else {
        "h-full rounded-full bg-primary transition-[width] duration-200"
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
            class: "w-full text-left px-2.5 py-[9px] rounded-(--radius) border border-border bg-card flex flex-col gap-1.5 hover:border-primary hover:bg-accent transition-colors",
            "data-testid": "quota-mini-gauge",
            title: "{tooltip}",
            onclick: move |_| {
                state.write().open_scheduler_tab(SchedulerTab::Quota);
            },
            div { class: "flex items-center justify-between flex-wrap gap-[5px] text-[11.5px] font-semibold",
                span { "{s.quota_title}" }
                if q.has_paused_tasks() {
                    span {
                        class: "inline-flex items-center gap-1 min-h-[22px] px-[7px] py-px rounded-full bg-warning-soft text-status-warning border border-status-warning/35 text-[11px] font-semibold whitespace-nowrap shrink-0",
                        "data-testid": "quota-paused-pill",
                        "{s.quota_paused_pill} ({q.quota_paused_task_ids.len()}) · {pct_str}"
                    }
                } else if q.enabled {
                    span { class: "num", "{pct_str}" }
                } else {
                    span { class: "num", "{s.quota_disabled}" }
                }
            }
            div { class: "h-1.5 rounded-full bg-muted overflow-hidden",
                div {
                    class: "{fill_class}",
                    style: if q.enabled { format!("width: {pct}%") } else { "width: 0%".to_string() },
                }
            }
            div { class: "flex items-center justify-between flex-wrap gap-1 text-[11px] text-muted-foreground",
                span { class: "num", "{usage_label}" }
                if q.enabled {
                    span { class: "num", "{s.quota_reset_prefix} {reset_str}" }
                }
            }
        }
    }
}
