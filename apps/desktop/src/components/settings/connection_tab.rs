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

    rsx! {
        div { class: "adm-settings-pane", "data-testid": "settings-tab-connection",
            // 1. Default Connections & FTP Data Mode
            section { class: "adm-settings-card",
                h3 { class: "adm-settings-card-title",
                    IconNetwork { size: 15 }
                    span { "{t.sec_connections}" }
                }
                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_default_conns}" }
                        input {
                            class: "adm-input num",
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

                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_ftp_mode}" }
                        select {
                            class: "adm-select",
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
            section { class: "adm-settings-card", "data-testid": "sec-host-rules",
                h3 { class: "adm-settings-card-title", "{t.sec_host_rules}" }
                if snap.host_connection_rules.is_empty() {
                    span { class: "adm-field-hint", "{t.host_rules_empty}" }
                } else {
                    div { class: "adm-rule-list",
                        for (idx, rule) in snap.host_connection_rules.iter().enumerate() {
                            div {
                                key: "host-rule-{idx}-{rule.pattern}",
                                class: "adm-rule-row",
                                div { class: "adm-rule-main",
                                    div { class: "adm-rule-title-line num",
                                        span { "{rule.pattern}" }
                                        span { class: "adm-pill-info", "{rule.max_connections} conns" }
                                    }
                                }
                                button {
                                    class: "adm-btn adm-btn-subtle adm-btn-icon",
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

                div { class: "adm-input-row",
                    input {
                        class: "adm-input num",
                        r#type: "text",
                        placeholder: "{t.ph_host_pattern}",
                        "data-testid": "inp-host-rule-pattern",
                        value: "{new_pattern}",
                        oninput: move |evt| new_pattern.set(evt.value()),
                    }
                    input {
                        class: "adm-input num",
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
                        class: "adm-btn adm-btn-primary",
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
            section { class: "adm-settings-card", "data-testid": "sec-limiter-quota",
                div { class: "adm-settings-card-head",
                    h3 { class: "adm-settings-card-title",
                        IconGauge { size: 15 }
                        span { "{t.sec_limiter_quota}" }
                    }
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        "data-testid": "btn-jump-scheduler-quota",
                        onclick: move |_| state.write().open_scheduler_tab(SchedulerTab::Quota),
                        "{t.btn_open_scheduler_quota}"
                    }
                }

                div { class: "adm-form-grid-2",
                    div { class: "adm-field adm-field-check-align",
                        label { class: "adm-check-label",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-speed-limiter",
                                checked: snap.speed_limiter_enabled,
                                onchange: move |evt| draft.write().speed_limiter_enabled = evt.checked(),
                            }
                            span { "{t.lbl_limiter_enabled}" }
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_limiter_kbps}" }
                        input {
                            class: "adm-input num",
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

                div { class: "adm-settings-divider" }

                label { class: "adm-check-label",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-quota-enabled",
                        checked: snap.download_quota.enabled,
                        onchange: move |evt| draft.write().download_quota.enabled = evt.checked(),
                    }
                    span { "{t.lbl_quota_enabled}" }
                }

                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_quota_limit_mb}" }
                        input {
                            class: "adm-input num",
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
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_quota_window_hours}" }
                        input {
                            class: "adm-input num",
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
