use adm_ipc::{
    AuthStatus, CreatePublishAccountRequest, LogoutPublishAccountRequest, MessageBody,
    PublishAccountDto, PublishAdapterKind, PublishPlatform, RefreshPublishAccountRequest,
    StartPublishAccountLoginRequest, UpdatePublishAccountRequest,
};
use dioxus::prelude::*;

use super::qr_modal::QrAuthModal;
use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconKey, IconPlus, IconRefresh, IconX};
use crate::state::DesktopState;

#[component]
pub fn AccountsWorkbench(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let bili_accounts = snap.creator.accounts_for_platform(PublishPlatform::Bilibili);
    let douyin_accounts = snap.creator.accounts_for_platform(PublishPlatform::Douyin);
    let active_qr = snap.creator.active_qr_auth.clone();
    drop(snap);

    let c = tr(lang).creator;
    let mut new_platform = use_signal(|| PublishPlatform::Bilibili);
    let mut new_alias = use_signal(String::new);
    let mut new_set_default = use_signal(|| false);
    let confirm_delete_id = use_signal(|| Option::<String>::None);
    let editing_alias = use_signal(|| Option::<(String, String)>::None);

    let ipc_add = ipc.clone();
    let ipc_refresh_all = ipc.clone();

    rsx! {
        section { class: "adm-creator-page", "data-testid": "view-accounts",
            header { class: "adm-settings-header",
                div {
                    h2 { class: "adm-overview-title", "{c.acc_title}" }
                    p { class: "adm-overview-desc", "{c.acc_desc}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle adm-btn-xs",
                    "data-testid": "btn-refresh-accounts",
                    onclick: move |_| ipc_refresh_all.send(MessageBody::ListPublishAccounts),
                    IconRefresh { size: 12 }
                    span { "{c.acc_btn_refresh}" }
                }
            }

            // Create new Publish Account bar
            section { class: "adm-settings-card",
                div { class: "adm-creator-row",
                    select {
                        class: "adm-select",
                        "data-testid": "select-new-account-platform",
                        value: "{new_platform.read().as_str()}",
                        onchange: move |evt| {
                            new_platform.set(match evt.value().as_str() {
                                "douyin" => PublishPlatform::Douyin,
                                _ => PublishPlatform::Bilibili,
                            });
                        },
                        option { value: "bilibili", "{c.acc_platform_bili}" }
                        option { value: "douyin", "{c.acc_platform_douyin}" }
                    }
                    input {
                        class: "adm-input",
                        style: "flex: 1; min-width: 180px;",
                        "data-testid": "input-new-account-alias",
                        placeholder: "{c.acc_alias_placeholder}",
                        value: "{new_alias}",
                        oninput: move |evt| new_alias.set(evt.value()),
                    }
                    label { class: "adm-check-row",
                        input {
                            r#type: "checkbox",
                            checked: *new_set_default.read(),
                            onchange: move |evt| new_set_default.set(evt.checked()),
                        }
                        span { "{c.acc_set_default}" }
                    }
                    button {
                        class: "adm-btn adm-btn-primary adm-btn-xs",
                        "data-testid": "btn-create-account",
                        disabled: new_alias.read().trim().is_empty(),
                        onclick: move |_| {
                            let alias = new_alias.read().trim().to_string();
                            if !alias.is_empty() {
                                ipc_add.send(MessageBody::CreatePublishAccount(
                                    CreatePublishAccountRequest {
                                        platform: *new_platform.read(),
                                        alias,
                                        set_default: *new_set_default.read(),
                                    },
                                ));
                                new_alias.set(String::new());
                                new_set_default.set(false);
                            }
                        },
                        IconPlus { size: 12 }
                        span { "{c.acc_btn_add}" }
                    }
                }
            }

            // Bilibili Accounts Group
            section { class: "adm-settings-card", "data-testid": "accounts-group-bilibili",
                h3 { class: "adm-settings-card-title",
                    IconKey { size: 15 }
                    span { "{c.acc_platform_bili} ({bili_accounts.len()})" }
                }
                if bili_accounts.is_empty() {
                    p { class: "adm-field-hint", "{c.acc_empty}" }
                } else {
                    div { class: "adm-creator-grid",
                        for acc in bili_accounts {
                            {render_account_card(acc, ipc.clone(), confirm_delete_id, editing_alias, c)}
                        }
                    }
                }
            }

            // Douyin Accounts Group
            section { class: "adm-settings-card", "data-testid": "accounts-group-douyin",
                h3 { class: "adm-settings-card-title",
                    IconKey { size: 15 }
                    span { "{c.acc_platform_douyin} ({douyin_accounts.len()})" }
                }
                if douyin_accounts.is_empty() {
                    p { class: "adm-field-hint", "{c.acc_empty}" }
                } else {
                    div { class: "adm-creator-grid",
                        for acc in douyin_accounts {
                            {render_account_card(acc, ipc.clone(), confirm_delete_id, editing_alias, c)}
                        }
                    }
                }
            }

            if let Some(ev) = active_qr {
                QrAuthModal { state, ipc: ipc.clone(), event: ev }
            }
        }
    }
}

fn auth_badge_class(st: AuthStatus) -> &'static str {
    match st {
        AuthStatus::Authenticated => "adm-creator-pill is-ok",
        AuthStatus::PendingQr => "adm-creator-pill is-warn",
        AuthStatus::Expired | AuthStatus::Unsupported => "adm-creator-pill is-err",
        AuthStatus::Unauthenticated => "adm-creator-pill",
    }
}

fn render_account_card(
    acc: PublishAccountDto,
    ipc: IpcHandle,
    mut confirm_delete_id: Signal<Option<String>>,
    mut editing_alias: Signal<Option<(String, String)>>,
    c: &'static crate::i18n::CreatorStrings,
) -> Element {
    let acc_id = acc.id.clone();
    let is_confirming_del = confirm_delete_id.read().as_deref() == Some(acc_id.as_str());
    let edit_val = editing_alias
        .read()
        .as_ref()
        .filter(|(id, _)| id == &acc_id)
        .map(|(_, val)| val.clone());

    let ipc_def = ipc.clone();
    let ipc_ref = ipc.clone();
    let ipc_logout = ipc.clone();
    let ipc_del = ipc.clone();
    let ipc_rename = ipc.clone();
    let ipc_qr1 = ipc.clone();
    let ipc_qr2 = ipc.clone();

    let id_def = acc_id.clone();
    let id_ref = acc_id.clone();
    let id_logout = acc_id.clone();
    let id_del = acc_id.clone();
    let id_del_arm = acc_id.clone();
    let id_edit_open = acc_id.clone();
    let alias_orig = acc.alias.clone();
    let id_qr1 = acc_id.clone();
    let id_qr2 = acc_id.clone();
    let id_input = acc_id.clone();

    rsx! {
        div {
            key: "acc-{acc_id}",
            class: "adm-creator-card",
            "data-testid": "account-card-{acc_id}",
            div { class: "adm-creator-card-head",
                if let Some(val) = edit_val {
                    div { class: "adm-creator-row", style: "flex: 1;",
                        input {
                            class: "adm-input",
                            value: "{val}",
                            oninput: move |evt| {
                                editing_alias.set(Some((id_input.clone(), evt.value())));
                            },
                        }
                        button {
                            class: "adm-btn adm-btn-primary adm-btn-xs",
                            onclick: move |_| {
                                if let Some((id, next_alias)) = editing_alias.read().clone() {
                                    ipc_rename.send(MessageBody::UpdatePublishAccount(
                                        UpdatePublishAccountRequest {
                                            account_id: id,
                                            alias: Some(next_alias),
                                            is_default: None,
                                        },
                                    ));
                                }
                                editing_alias.set(None);
                            },
                            "✓"
                        }
                    }
                } else {
                    div { class: "adm-creator-badges",
                        strong { "{acc.alias}" }
                        if acc.is_default {
                            span { class: "adm-creator-pill is-ok", "{c.acc_badge_default}" }
                        }
                    }
                }
                button {
                    class: "adm-btn adm-btn-subtle adm-btn-xs",
                    onclick: move |_| {
                        editing_alias.set(Some((id_edit_open.clone(), alias_orig.clone())));
                    },
                    "✎"
                }
            }

            if acc.remote_nickname.is_some() || acc.remote_uid.is_some() {
                div { class: "adm-field-hint num",
                    "{acc.remote_nickname.as_deref().unwrap_or(\"\")} ({acc.remote_uid.as_deref().unwrap_or(\"-\")})"
                }
            }

            div { class: "adm-creator-badges",
                if acc.platform == PublishPlatform::Bilibili {
                    span { class: "{auth_badge_class(acc.biliup_auth_status)}", "biliup: {acc.biliup_auth_status.as_str()}" }
                    span { class: "{auth_badge_class(acc.bili_cli_auth_status)}", "bilibili-cli: {acc.bili_cli_auth_status.as_str()}" }
                } else {
                    span { class: "{auth_badge_class(acc.douyin_cli_auth_status)}", "douyin-open-cli: {acc.douyin_cli_auth_status.as_str()}" }
                }
            }

            div { class: "adm-creator-row",
                if acc.platform == PublishPlatform::Bilibili {
                    button {
                        class: "adm-btn adm-btn-primary adm-btn-xs",
                        onclick: move |_| {
                            ipc_qr1.send(MessageBody::StartPublishAccountLogin(
                                StartPublishAccountLoginRequest {
                                    account_id: id_qr1.clone(),
                                    adapter: PublishAdapterKind::Biliup,
                                },
                            ));
                        },
                        "{c.acc_btn_qr_login} (biliup)"
                    }
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        onclick: move |_| {
                            ipc_qr2.send(MessageBody::StartPublishAccountLogin(
                                StartPublishAccountLoginRequest {
                                    account_id: id_qr2.clone(),
                                    adapter: PublishAdapterKind::BilibiliCli,
                                },
                            ));
                        },
                        "{c.acc_btn_qr_login} (bili)"
                    }
                } else {
                    button {
                        class: "adm-btn adm-btn-primary adm-btn-xs",
                        onclick: move |_| {
                            ipc_qr1.send(MessageBody::StartPublishAccountLogin(
                                StartPublishAccountLoginRequest {
                                    account_id: id_qr1.clone(),
                                    adapter: PublishAdapterKind::DouyinOpenCli,
                                },
                            ));
                        },
                        "{c.acc_btn_qr_login}"
                    }
                }
                if !acc.is_default {
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        onclick: move |_| {
                            ipc_def.send(MessageBody::UpdatePublishAccount(
                                UpdatePublishAccountRequest {
                                    account_id: id_def.clone(),
                                    alias: None,
                                    is_default: Some(true),
                                },
                            ));
                        },
                        "{c.acc_badge_default}"
                    }
                }
                button {
                    class: "adm-btn adm-btn-subtle adm-btn-xs",
                    onclick: move |_| {
                        ipc_ref.send(MessageBody::RefreshPublishAccountStatus(
                            RefreshPublishAccountRequest {
                                account_id: id_ref.clone(),
                            },
                        ));
                    },
                    "{c.acc_btn_refresh}"
                }
                button {
                    class: "adm-btn adm-btn-subtle adm-btn-xs",
                    onclick: move |_| {
                        ipc_logout.send(MessageBody::LogoutPublishAccount(
                            LogoutPublishAccountRequest {
                                account_id: id_logout.clone(),
                                adapter: None,
                            },
                        ));
                    },
                    "{c.acc_btn_logout}"
                }
            }

            if is_confirming_del {
                div { class: "adm-creator-notice",
                    span { "{c.acc_confirm_delete}" }
                    div { class: "adm-creator-row", style: "margin-top: 6px;",
                        button {
                            class: "adm-btn adm-btn-danger adm-btn-xs",
                            onclick: move |_| {
                                ipc_del.send(MessageBody::DeletePublishAccount {
                                    account_id: id_del.clone(),
                                });
                                confirm_delete_id.set(None);
                            },
                            "{c.acc_btn_delete}"
                        }
                        button {
                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                            onclick: move |_| confirm_delete_id.set(None),
                            IconX { size: 11 }
                        }
                    }
                }
            } else {
                div { class: "adm-creator-row",
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        onclick: move |_| confirm_delete_id.set(Some(id_del_arm.clone())),
                        "{c.acc_btn_delete}"
                    }
                }
            }
        }
    }
}
