use adm_ipc::{AppSettings, HostConnectionRule};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::icons::{IconGauge, IconNetwork, IconPlus, IconTrash};
use crate::state::{DesktopState, SchedulerTab};

#[component]
pub fn ConnectionTab(
    mut state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
) -> Element {
    let lang = state.read().ui.language;
    let t = tr(lang).settings;
    let snap = draft.read().clone();

    let mut new_pattern = use_signal(String::new);
    let mut new_max_conns = use_signal(|| "4".to_string());

    let card = "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]";
    let card_title = "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]";
    let field = "flex flex-col gap-[5px] min-w-0";
    let lbl = "text-[11.5px] font-semibold text-muted-foreground";
    let chk_lbl = "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer";
    let inp = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let inp_flex = "flex-1 min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let btn_icon = "inline-flex items-center justify-center w-8 h-8 p-0 rounded-(--radius) border border-border bg-card text-foreground transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_subtle_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_primary = "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:opacity-90 disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-connection",
            // 1. Default Connections & FTP Data Mode
            section { class: card,
                h3 { class: card_title,
                    IconNetwork { size: 15 }
                    span { "{t.sec_connections}" }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_default_conns}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "1",
                            max: "32",
                            "data-testid": "inp-default-max-conns",
                            value: "{snap.default_max_connections}",
                            oninput: move |evt| {
                                if let Ok(n) = evt.value().parse::<usize>() {
                                    draft.write().default_max_connections = n.clamp(1, 32);
                                }
                            },
                        }
                    }

                    div { class: field,
                        label { class: lbl, "{t.lbl_ftp_mode}" }
                        select {
                            class: inp,
                            "data-testid": "sel-ftp-mode",
                            value: "{snap.ftp_data_mode}",
                            onchange: move |evt| draft.write().ftp_data_mode = evt.value(),
                            option { value: "auto", "{t.ftp_auto}" }
                            option { value: "passive", "{t.ftp_passive}" }
                            option { value: "active", "{t.ftp_active}" }
                        }
                    }
                }
            }

            // 2. Per-Host Connection Rules CRUD
            section { class: card, "data-testid": "sec-host-rules",
                h3 { class: card_title, "{t.sec_host_rules}" }
                if snap.host_connection_rules.is_empty() {
                    span { class: "text-[11px] text-muted-foreground", "{t.host_rules_empty}" }
                } else {
                    div { class: "flex flex-col gap-[7px]",
                        for (idx, rule) in snap.host_connection_rules.iter().enumerate() {
                            div {
                                key: "host-rule-{idx}-{rule.pattern}",
                                class: "flex items-center justify-between gap-2.5 px-[11px] py-[9px] rounded-(--radius) border border-border bg-sidebar",
                                div { class: "flex-1 min-w-0 flex flex-col gap-[3px]",
                                    div { class: "flex items-center gap-[7px] flex-wrap text-[12.5px] font-semibold num",
                                        span { "{rule.pattern}" }
                                        span { class: "inline-flex items-center gap-1 h-6 px-2 rounded-full bg-info-soft text-status-info text-[11px] font-semibold", "{rule.max_connections} conns" }
                                    }
                                }
                                button {
                                    class: btn_icon,
                                    title: "{t.btn_delete}",
                                    onclick: move |_| {
                                        let mut d = draft.write();
                                        if idx < d.host_connection_rules.len() {
                                            d.host_connection_rules.remove(idx);
                                        }
                                    },
                                    IconTrash { size: 13 }
                                }
                            }
                        }
                    }
                }

                div { class: "flex items-center gap-1.5 w-full",
                    input {
                        class: "{inp_flex} num",
                        r#type: "text",
                        placeholder: "{t.ph_host_pattern}",
                        "data-testid": "inp-host-rule-pattern",
                        value: "{new_pattern}",
                        oninput: move |evt| new_pattern.set(evt.value()),
                    }
                    input {
                        class: "{inp} num",
                        style: "width: 96px; flex: 0 0 96px;",
                        r#type: "number",
                        min: "1",
                        max: "32",
                        title: "{t.lbl_max_conns}",
                        "data-testid": "inp-host-rule-conns",
                        value: "{new_max_conns}",
                        oninput: move |evt| new_max_conns.set(evt.value()),
                    }
                    button {
                        class: btn_primary,
                        disabled: new_pattern.read().trim().is_empty(),
                        "data-testid": "btn-add-host-rule",
                        onclick: move |_| {
                            let pattern = new_pattern.read().trim().to_string();
                            if pattern.is_empty() {
                                return;
                            }
                            let conns = new_max_conns.read().trim().parse::<usize>().unwrap_or(4).clamp(1, 32);
                            let mut d = draft.write();
                            if let Some(existing) = d
                                .host_connection_rules
                                .iter_mut()
                                .find(|r| r.pattern.eq_ignore_ascii_case(&pattern))
                            {
                                existing.max_connections = conns;
                            } else {
                                d.host_connection_rules.push(HostConnectionRule {
                                    pattern,
                                    max_connections: conns,
                                });
                            }
                            new_pattern.set(String::new());
                        },
                        IconPlus { size: 13 }
                        span { "{t.btn_add}" }
                    }
                }
            }

            // 3. Global Speed Limiter & Sliding-Window Download Quota Quick Config
            section { class: card, "data-testid": "sec-limiter-quota",
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    h3 { class: card_title,
                        IconGauge { size: 15 }
                        span { "{t.sec_limiter_quota}" }
                    }
                    button {
                        class: btn_subtle_xs,
                        "data-testid": "btn-jump-scheduler-quota",
                        onclick: move |_| state.write().open_scheduler_tab(SchedulerTab::Quota),
                        "{t.btn_open_scheduler_quota}"
                    }
                }

                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "{field} justify-end pb-[5px]",
                        label { class: chk_lbl,
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-speed-limiter",
                                checked: snap.speed_limiter_enabled,
                                onchange: move |evt| draft.write().speed_limiter_enabled = evt.checked(),
                            }
                            span { "{t.lbl_limiter_enabled}" }
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_limiter_kbps}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "0",
                            "data-testid": "inp-speed-limit-kbps",
                            value: "{snap.global_speed_limit_kbps}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().parse::<u64>() {
                                    draft.write().global_speed_limit_kbps = v;
                                }
                            },
                        }
                    }
                }

                div { class: "h-px bg-border my-0.5" }

                label { class: chk_lbl,
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-quota-enabled",
                        checked: snap.download_quota.enabled,
                        onchange: move |evt| draft.write().download_quota.enabled = evt.checked(),
                    }
                    span { "{t.lbl_quota_enabled}" }
                }

                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_quota_limit_mb}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "1",
                            "data-testid": "inp-quota-limit-mb",
                            value: "{snap.download_quota.limit_mb}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().parse::<u64>() {
                                    draft.write().download_quota.limit_mb = v.max(1);
                                }
                            },
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_quota_window_hours}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "1",
                            max: "168",
                            "data-testid": "inp-quota-window-hours",
                            value: "{snap.download_quota.window_hours}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().parse::<u32>() {
                                    draft.write().download_quota.window_hours = v.clamp(1, 168);
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}
