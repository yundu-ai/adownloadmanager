use adm_ipc::{AppSettings, SiteLogin};
use dioxus::prelude::*;

use super::helpers::{has_saved_password, resolve_password_edit};
use crate::i18n::tr;
use crate::icons::{IconEdit, IconKey, IconPlus, IconTrash};
use crate::state::DesktopState;

#[component]
pub fn SiteLoginsTab(
    state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
) -> Element {
    let lang = state.read().ui.language;
    let t = tr(lang).settings;
    let logins = draft.read().site_logins.clone();

    let mut editing_idx = use_signal(|| Option::<usize>::None);
    let mut existing_pw = use_signal(String::new);
    let mut pattern = use_signal(String::new);
    let mut path_prefix = use_signal(String::new);
    let mut protocol = use_signal(|| "all".to_string());
    let mut username = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut domain = use_signal(String::new);

    let is_editing = editing_idx.read().is_some();
    let has_prev_pw = is_editing && has_saved_password(&existing_pw.read());

    rsx! {
        div { class: "adm-settings-pane", "data-testid": "settings-tab-site-logins",
            section { class: "adm-settings-card",
                div { class: "adm-settings-card-head",
                    div {
                        h3 { class: "adm-settings-card-title",
                            IconKey { size: 15 }
                            span { "{t.sec_site_logins}" }
                        }
                        p { class: "adm-settings-card-desc", "{t.sec_site_logins_desc}" }
                    }
                }

                if logins.is_empty() {
                    span { class: "adm-field-hint", "{t.site_logins_empty}" }
                } else {
                    div { class: "adm-rule-list", "data-testid": "site-logins-list",
                        for (idx, login) in logins.into_iter().enumerate() {
                            {
                                let edit_login = login.clone();
                                let prefix_str = if login.path_prefix.trim().is_empty() {
                                    "/".to_string()
                                } else {
                                    login.path_prefix.clone()
                                };
                                let domain_str = login.domain.clone().unwrap_or_default();
                                let pw_saved = has_saved_password(&login.password);
                                rsx! {
                                    div {
                                        key: "login-{idx}-{login.pattern}-{login.path_prefix}",
                                        class: "adm-rule-row",
                                        "data-testid": "site-login-row-{idx}",
                                        div { class: "adm-rule-main",
                                            div { class: "adm-rule-title-line num",
                                                span { "{login.pattern}" }
                                                span { class: "adm-pill-info", "{prefix_str}" }
                                                span { class: "adm-nav-count", "{login.protocol}" }
                                                if pw_saved {
                                                    span { class: "adm-status-badge is-completed", "{t.password_saved_badge}" }
                                                }
                                            }
                                            div { class: "adm-rule-meta num",
                                                "{t.lbl_username}: {login.username}"
                                                if !domain_str.is_empty() {
                                                    " · NTLM: {domain_str}"
                                                }
                                            }
                                        }
                                        div { class: "adm-rule-actions",
                                            button {
                                                class: "adm-btn adm-btn-subtle adm-btn-icon",
                                                title: "{t.btn_edit}",
                                                onclick: move |_| {
                                                    editing_idx.set(Some(idx));
                                                    existing_pw.set(edit_login.password.clone());
                                                    pattern.set(edit_login.pattern.clone());
                                                    path_prefix.set(edit_login.path_prefix.clone());
                                                    protocol.set(edit_login.protocol.clone());
                                                    username.set(edit_login.username.clone());
                                                    password.set(String::new());
                                                    domain.set(edit_login.domain.clone().unwrap_or_default());
                                                },
                                                IconEdit { size: 13 }
                                            }
                                            button {
                                                class: "adm-btn adm-btn-subtle adm-btn-icon",
                                                title: "{t.btn_delete}",
                                                onclick: move |_| {
                                                    let mut d = draft.write();
                                                    if idx < d.site_logins.len() {
                                                        d.site_logins.remove(idx);
                                                    }
                                                    if *editing_idx.read() == Some(idx) {
                                                        editing_idx.set(None);
                                                        existing_pw.set(String::new());
                                                    }
                                                },
                                                IconTrash { size: 13 }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Add / Edit Site Login Form
            section { class: "adm-settings-card", "data-testid": "site-login-form",
                h3 { class: "adm-settings-card-title",
                    IconPlus { size: 14 }
                    span { {if is_editing { t.btn_update } else { t.btn_add }} }
                }
                div { class: "adm-form-grid-3",
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_login_pattern}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            placeholder: "files.example.com",
                            "data-testid": "inp-login-pattern",
                            value: "{pattern}",
                            oninput: move |evt| pattern.set(evt.value()),
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_login_path_prefix}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            placeholder: "{t.ph_login_path_prefix}",
                            "data-testid": "inp-login-path-prefix",
                            value: "{path_prefix}",
                            oninput: move |evt| path_prefix.set(evt.value()),
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_login_protocol}" }
                        select {
                            class: "adm-select",
                            "data-testid": "sel-login-protocol",
                            value: "{protocol}",
                            onchange: move |evt| protocol.set(evt.value()),
                            option { value: "all", "All (HTTP + FTP)" }
                            option { value: "http", "HTTP / HTTPS" }
                            option { value: "ftp", "FTP / FTPS" }
                        }
                    }
                }

                div { class: "adm-form-grid-3",
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_username}" }
                        input {
                            class: "adm-input",
                            r#type: "text",
                            "data-testid": "inp-login-username",
                            value: "{username}",
                            oninput: move |evt| username.set(evt.value()),
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_password}" }
                        input {
                            class: "adm-input",
                            r#type: "password",
                            placeholder: if has_prev_pw { t.ph_password_redacted } else { "" },
                            "data-testid": "inp-login-password",
                            value: "{password}",
                            oninput: move |evt| password.set(evt.value()),
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_login_domain}" }
                        input {
                            class: "adm-input",
                            r#type: "text",
                            placeholder: "CORP",
                            "data-testid": "inp-login-domain",
                            value: "{domain}",
                            oninput: move |evt| domain.set(evt.value()),
                        }
                    }
                }

                div { class: "adm-form-row-between",
                    div {}
                    div { class: "adm-settings-dirty-actions",
                        if is_editing {
                            button {
                                class: "adm-btn adm-btn-subtle",
                                onclick: move |_| {
                                    editing_idx.set(None);
                                    existing_pw.set(String::new());
                                    pattern.set(String::new());
                                    path_prefix.set(String::new());
                                    protocol.set("all".into());
                                    username.set(String::new());
                                    password.set(String::new());
                                    domain.set(String::new());
                                },
                                "{t.btn_cancel}"
                            }
                        }
                        button {
                            class: "adm-btn adm-btn-primary",
                            disabled: pattern.read().trim().is_empty() || username.read().trim().is_empty(),
                            "data-testid": "btn-save-site-login",
                            onclick: move |_| {
                                let final_pw = resolve_password_edit(&password.read(), &existing_pw.read());
                                let dom_trim = domain.read().trim().to_string();
                                let entry = SiteLogin {
                                    pattern: pattern.read().trim().to_string(),
                                    path_prefix: path_prefix.read().trim().to_string(),
                                    protocol: protocol.read().clone(),
                                    username: username.read().trim().to_string(),
                                    password: final_pw,
                                    domain: (!dom_trim.is_empty()).then_some(dom_trim),
                                };
                                let mut d = draft.write();
                                if let Some(idx) = *editing_idx.read() {
                                    if idx < d.site_logins.len() {
                                        d.site_logins[idx] = entry;
                                    } else {
                                        d.site_logins.push(entry);
                                    }
                                } else {
                                    d.site_logins.push(entry);
                                }
                                editing_idx.set(None);
                                existing_pw.set(String::new());
                                pattern.set(String::new());
                                path_prefix.set(String::new());
                                protocol.set("all".into());
                                username.set(String::new());
                                password.set(String::new());
                                domain.set(String::new());
                            },
                            {if is_editing { t.btn_update } else { t.btn_add }}
                        }
                    }
                }
            }
        }
    }
}
