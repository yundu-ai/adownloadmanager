use adm_ipc::MessageBody;
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::scheduler::helpers::{
    format_quota_reset_countdown, format_quota_usage_percent, quota_paused_tasks,
    quota_usage_pct_u64,
};
use crate::format::format_bytes;
use crate::i18n::tr;
use crate::icons::{IconCheckCircle, IconGauge, IconPlay};
use crate::state::DesktopState;

#[component]
pub fn QuotaPanel(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let init_cfg = state.peek().settings.download_quota.clone();
    let mut synced_cfg = use_signal(move || init_cfg.clone());
    let mut enabled = use_signal(|| synced_cfg.peek().enabled);
    let mut limit_mb = use_signal(|| synced_cfg.peek().limit_mb.to_string());
    let mut window_hours = use_signal(|| synced_cfg.peek().window_hours.to_string());

    use_effect(move || {
        let cfg = state.read().settings.download_quota.clone();
        if *synced_cfg.peek() != cfg {
            synced_cfg.set(cfg.clone());
            enabled.set(cfg.enabled);
            limit_mb.set(cfg.limit_mb.to_string());
            window_hours.set(cfg.window_hours.to_string());
        }
    });

    let snap = state.read();
    let lang = snap.ui.language;
    let quota_opt = snap.quota.clone();
    let paused_tasks = quota_paused_tasks(&snap);
    let fallback_cfg = snap.settings.download_quota.clone();
    let queues = snap.queues.clone();
    drop(snap);

    let s = tr(lang);
    let sc = s.scheduler;

    let (live_enabled, used_bytes, limit_bytes, remaining_bytes, reset_in_secs) =
        if let Some(ref q) = quota_opt {
            (
                q.enabled,
                q.used_bytes,
                q.limit_bytes,
                q.remaining_bytes,
                q.reset_in_secs,
            )
        } else {
            let lb = fallback_cfg.limit_mb.saturating_mul(1024 * 1024);
            (fallback_cfg.enabled, 0, lb, lb, 0)
        };

    let pct = quota_usage_pct_u64(used_bytes, limit_bytes, live_enabled);
    let pct_str = format_quota_usage_percent(used_bytes, limit_bytes, live_enabled);
    let reset_str = format_quota_reset_countdown(live_enabled, reset_in_secs, lang);
    let fill_cls = if !live_enabled {
        "h-full rounded-full bg-primary transition-[width] duration-200"
    } else if pct >= 95 || !paused_tasks.is_empty() {
        "h-full rounded-full bg-status-danger transition-[width] duration-200"
    } else if pct >= 75 {
        "h-full rounded-full bg-status-warning transition-[width] duration-200"
    } else {
        "h-full rounded-full bg-primary transition-[width] duration-200"
    };

    let ipc_save = ipc.clone();
    let card_cls = "px-3.5 py-[13px] rounded-(--radius) border border-border bg-sidebar flex flex-col gap-2.5";

    rsx! {
        div { class: "flex flex-col gap-3", "data-testid": "scheduler-quota-panel",
            // Live Sliding-Window Quota Gauge & Stats
            div { class: "{card_cls}", "data-testid": "quota-live-card",
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconGauge { size: 15 }
                        span { "{s.sidebar.quota_title}" }
                    }
                    span { class: "text-xs font-bold text-primary num",
                        if live_enabled { "{pct_str}" } else { "{s.sidebar.quota_disabled}" }
                    }
                }
                div { class: "h-2.5 rounded-full bg-muted overflow-hidden",
                    div {
                        class: "{fill_cls}",
                        style: if live_enabled { format!("width: {pct}%") } else { "width: 0%".to_string() },
                    }
                }
                div { class: "grid grid-cols-3 gap-2.5",
                    div { class: "px-2.5 py-[9px] rounded-sm border border-border bg-card flex flex-col gap-1",
                        span { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.quota_used_label}" }
                        span { class: "text-[13px] font-semibold num",
                            "{format_bytes(used_bytes)} / {format_bytes(limit_bytes)}"
                        }
                    }
                    div { class: "px-2.5 py-[9px] rounded-sm border border-border bg-card flex flex-col gap-1",
                        span { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.quota_remaining_label}" }
                        span { class: "text-[13px] font-semibold num", "{format_bytes(remaining_bytes)}" }
                    }
                    div { class: "px-2.5 py-[9px] rounded-sm border border-border bg-card flex flex-col gap-1",
                        span { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.quota_reset_label}" }
                        span { class: "text-[13px] font-semibold num", "{reset_str}" }
                    }
                }
            }

            // Sliding-Window Quota Configuration Form
            form {
                class: "{card_cls}",
                "data-testid": "quota-config-form",
                onsubmit: move |evt| {
                    evt.prevent_default();
                    let next_enabled = *enabled.read();
                    let parsed_mb = limit_mb
                        .read()
                        .trim()
                        .parse::<u64>()
                        .unwrap_or(fallback_cfg.limit_mb)
                        .max(1);
                    let parsed_hours = window_hours
                        .read()
                        .trim()
                        .parse::<u32>()
                        .unwrap_or(fallback_cfg.window_hours)
                        .clamp(1, 168);

                    let next_settings = {
                        let mut st = state.write();
                        st.settings.download_quota.enabled = next_enabled;
                        st.settings.download_quota.limit_mb = parsed_mb;
                        st.settings.download_quota.window_hours = parsed_hours;
                        st.ui.transient_notice = Some(sc.quota_saved_notice.to_string());
                        st.settings.clone()
                    };
                    ipc_save.send(MessageBody::UpdateSettings {
                        settings: next_settings,
                    });
                    ipc_save.send(MessageBody::GetQuotaStatus);
                },
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold", "{sc.quota_section_config}" }
                }
                label { class: "inline-flex items-center gap-1.5 text-[12.5px] cursor-pointer",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-quota-enabled",
                        checked: *enabled.read(),
                        onchange: move |evt| enabled.set(evt.checked()),
                    }
                    span { "{sc.quota_enabled_label}" }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-1.5 min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.quota_limit_mb_label}" }
                        input {
                            class: "w-full min-w-0 h-8 px-2.5 rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft num",
                            r#type: "number",
                            min: "1",
                            "data-testid": "input-quota-limit-mb",
                            value: "{limit_mb}",
                            oninput: move |evt| limit_mb.set(evt.value()),
                        }
                    }
                    div { class: "flex flex-col gap-1.5 min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.quota_window_hours_label}" }
                        input {
                            class: "w-full min-w-0 h-8 px-2.5 rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft num",
                            r#type: "number",
                            min: "1",
                            max: "168",
                            "data-testid": "input-quota-window-hours",
                            value: "{window_hours}",
                            oninput: move |evt| window_hours.set(evt.value()),
                        }
                    }
                }
                div { class: "flex justify-end",
                    button {
                        r#type: "submit",
                        class: "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:bg-primary/90",
                        "data-testid": "btn-save-quota",
                        IconCheckCircle { size: 14 }
                        span { "{sc.quota_save_btn}" }
                    }
                }
            }

            // Live QuotaPaused Tasks List with One-Click Ignore & Resume
            div { class: "{card_cls}", "data-testid": "quota-paused-list",
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold", "{sc.quota_paused_section}" }
                    span { class: "text-[11px] text-muted-foreground px-1.5 py-0.5 rounded-full bg-muted shrink-0 num", "{paused_tasks.len()}" }
                }
                if paused_tasks.is_empty() {
                    div { class: "text-[11px] text-muted-foreground", "{sc.quota_paused_empty}" }
                } else {
                    div { class: "flex flex-col gap-[7px]",
                        for task in paused_tasks.into_iter() {
                            {
                                let tid = task.task_id.clone();
                                let tid_btn = tid.clone();
                                let ipc_btn = ipc.clone();
                                let qname = queues
                                    .iter()
                                    .find(|q| q.queue_id == task.queue_id)
                                    .map(|q| q.name.as_str())
                                    .unwrap_or(task.queue_id.as_str())
                                    .to_string();
                                let progress_str = match task.total_bytes {
                                    Some(tot) if tot > 0 => format!(
                                        "{} / {}",
                                        format_bytes(task.downloaded_bytes),
                                        format_bytes(tot)
                                    ),
                                    _ => format_bytes(task.downloaded_bytes),
                                };
                                rsx! {
                                    div {
                                        key: "qp-{tid}",
                                        class: "flex items-center justify-between gap-2 px-2.5 py-[9px] rounded-sm border border-border bg-card",
                                        "data-testid": "quota-paused-row-{tid}",
                                        div { class: "min-w-0 flex flex-col gap-0.5",
                                            span { class: "text-[12.5px] font-semibold truncate max-w-[340px]", title: "{task.filename}", "{task.filename}" }
                                            span { class: "text-[11px] text-muted-foreground num", "{qname} · {progress_str}" }
                                        }
                                        button {
                                            class: "inline-flex items-center justify-center gap-1.5 h-7 px-2.5 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-xs font-semibold whitespace-nowrap transition-colors hover:bg-primary/90",
                                            "data-testid": "btn-ignore-quota-{tid}",
                                            onclick: move |_| {
                                                if let Some(t) = state.write().tasks.get_mut(&tid_btn) {
                                                    t.ignore_quota = true;
                                                }
                                                ipc_btn.send(MessageBody::UpdateTaskProperties {
                                                    task_id: tid_btn.clone(),
                                                    url: None,
                                                    filename: None,
                                                    save_dir: None,
                                                    referer: None,
                                                    description: None,
                                                    headers: None,
                                                    speed_limit_bps: None,
                                                    expected_checksum: None,
                                                    force_sync_without_validator: None,
                                                    ignore_quota: Some(true),
                                                });
                                                ipc_btn.send(MessageBody::ListTasks);
                                                ipc_btn.send(MessageBody::GetQuotaStatus);
                                            },
                                            IconPlay { size: 12 }
                                            span { "{sc.quota_ignore_resume_btn}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
