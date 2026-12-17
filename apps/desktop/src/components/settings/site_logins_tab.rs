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

    let card = "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]";
    let card_title = "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]";
    let field = "flex flex-col gap-[5px] min-w-0";
    let lbl = "text-[11.5px] font-semibold text-muted-foreground";
    let inp = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let btn_subtle = "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_icon = "inline-flex items-center justify-center w-8 h-8 p-0 rounded-(--radius) border border-border bg-card text-foreground transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_primary = "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:opacity-90 disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-site-logins",
            section { class: card,
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    div {
                        h3 { class: card_title,
                            IconKey { size: 15 }
                            span { "{t.sec_site_logins}" }
                        }
                        p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{t.sec_site_logins_desc}" }
                    }
                }

                if logins.is_empty() {
                    span { class: "text-[11px] text-muted-foreground", "{t.site_logins_empty}" }
                } else {
                    div { class: "flex flex-col gap-[7px]", "data-testid": "site-logins-list",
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
                                        class: "flex items-center justify-between gap-2.5 px-[11px] py-[9px] rounded-(--radius) border border-border bg-sidebar",
                                        "data-testid": "site-login-row-{idx}",
                                        div { class: "flex-1 min-w-0 flex flex-col gap-[3px]",
                                            div { class: "flex items-center gap-[7px] flex-wrap text-[12.5px] font-semibold num",
                                                span { "{login.pattern}" }
                                                span { class: "inline-flex items-center gap-1 h-6 px-2 rounded-full bg-info-soft text-status-info text-[11px] font-semibold", "{prefix_str}" }
                                                span { class: "text-[11px] text-muted-foreground px-1.5 py-px rounded-full bg-muted shrink-0", "{login.protocol}" }
                                                if pw_saved {
                                                    span { class: "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-accent-soft text-status-ok", "{t.password_saved_badge}" }
                                                }
                                            }
                                            div { class: "text-[11.5px] text-muted-foreground truncate num",
                                                "{t.lbl_username}: {login.username}"
                                                if !domain_str.is_empty() {
                                                    " · NTLM: {domain_str}"
                                                }
                                            }
                                        }
                                        div { class: "inline-flex items-center gap-[5px] shrink-0",
                                            button {
                                                class: btn_icon,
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
                                                class: btn_icon,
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
            section { class: card, "data-testid": "site-login-form",
                h3 { class: card_title,
                    IconPlus { size: 14 }
                    span { {if is_editing { t.btn_update } else { t.btn_add }} }
                }
                div { class: "grid grid-cols-3 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_login_pattern}" }
                        input {
                            class: "{inp} num",
                            r#type: "text",
                            placeholder: "files.example.com",
                            "data-testid": "inp-login-pattern",
                            value: "{pattern}",
                            oninput: move |evt| pattern.set(evt.value()),
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_login_path_prefix}" }
                        input {
                            class: "{inp} num",
                            r#type: "text",
                            placeholder: "{t.ph_login_path_prefix}",
                            "data-testid": "inp-login-path-prefix",
                            value: "{path_prefix}",
                            oninput: move |evt| path_prefix.set(evt.value()),
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_login_protocol}" }
                        select {
                            class: inp,
                            "data-testid": "sel-login-protocol",
                            value: "{protocol}",
                            onchange: move |evt| protocol.set(evt.value()),
                            option { value: "all", "All (HTTP + FTP)" }
                            option { value: "http", "HTTP / HTTPS" }
                            option { value: "ftp", "FTP / FTPS" }
                        }
                    }
                }

                div { class: "grid grid-cols-3 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_username}" }
                        input {
                            class: inp,
                            r#type: "text",
                            "data-testid": "inp-login-username",
                            value: "{username}",
                            oninput: move |evt| username.set(evt.value()),
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_password}" }
                        input {
                            class: inp,
                            r#type: "password",
                            placeholder: if has_prev_pw { t.ph_password_redacted } else { "" },
                            "data-testid": "inp-login-password",
                            value: "{password}",
                            oninput: move |evt| password.set(evt.value()),
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_login_domain}" }
                        input {
                            class: inp,
                            r#type: "text",
                            placeholder: "CORP",
                            "data-testid": "inp-login-domain",
                            value: "{domain}",
                            oninput: move |evt| domain.set(evt.value()),
                        }
                    }
                }

                div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                    div {}
                    div { class: "flex items-center gap-2",
                        if is_editing {
                            button {
                                class: btn_subtle,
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
                            class: btn_primary,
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
