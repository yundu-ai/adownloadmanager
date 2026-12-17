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
        section { class: "flex min-h-0 flex-1 flex-col gap-3.5 overflow-y-auto px-5 pt-4 pb-6", "data-testid": "view-accounts",
            header { class: "flex shrink-0 items-start justify-between gap-3.5",
                div {
                    h2 { class: "m-0 text-base font-semibold text-foreground", "{c.acc_title}" }
                    p { class: "m-0 mt-0.5 text-xs text-muted-foreground", "{c.acc_desc}" }
                }
                button {
                    class: "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                    "data-testid": "btn-refresh-accounts",
                    onclick: move |_| ipc_refresh_all.send(MessageBody::ListPublishAccounts),
                    IconRefresh { size: 12 }
                    span { "{c.acc_btn_refresh}" }
                }
            }

            // Create new Publish Account bar
            section { class: "flex flex-col gap-2.5 rounded-lg border border-border bg-card px-4 py-3.5 text-card-foreground",
                div { class: "flex flex-wrap items-center gap-2",
                    select {
                        class: "h-8 min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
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
                        class: "h-8 min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                        style: "flex: 1; min-width: 180px;",
                        "data-testid": "input-new-account-alias",
                        placeholder: "{c.acc_alias_placeholder}",
                        value: "{new_alias}",
                        oninput: move |evt| new_alias.set(evt.value()),
                    }
                    label { class: "inline-flex cursor-pointer items-center gap-1.5 text-[12.5px]",
                        input {
                            r#type: "checkbox",
                            checked: *new_set_default.read(),
                            onchange: move |evt| new_set_default.set(evt.checked()),
                        }
                        span { "{c.acc_set_default}" }
                    }
                    button {
                        class: "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-2 text-[11.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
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
            section { class: "flex flex-col gap-2.5 rounded-lg border border-border bg-card px-4 py-3.5 text-card-foreground", "data-testid": "accounts-group-bilibili",
                h3 { class: "m-0 inline-flex items-center gap-1.5 text-[13.5px] font-semibold",
                    IconKey { size: 15 }
                    span { "{c.acc_platform_bili} ({bili_accounts.len()})" }
                }
                if bili_accounts.is_empty() {
                    p { class: "m-0 text-[11px] text-muted-foreground", "{c.acc_empty}" }
                } else {
                    div { class: "grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-3",
                        for acc in bili_accounts {
                            {render_account_card(acc, ipc.clone(), confirm_delete_id, editing_alias, c)}
                        }
                    }
                }
            }

            // Douyin Accounts Group
            section { class: "flex flex-col gap-2.5 rounded-lg border border-border bg-card px-4 py-3.5 text-card-foreground", "data-testid": "accounts-group-douyin",
                h3 { class: "m-0 inline-flex items-center gap-1.5 text-[13.5px] font-semibold",
                    IconKey { size: 15 }
                    span { "{c.acc_platform_douyin} ({douyin_accounts.len()})" }
                }
                if douyin_accounts.is_empty() {
                    p { class: "m-0 text-[11px] text-muted-foreground", "{c.acc_empty}" }
                } else {
                    div { class: "grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-3",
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
        AuthStatus::Authenticated => {
            "inline-flex items-center gap-1 rounded-full border border-status-ok/45 bg-accent-soft px-2 py-0.5 text-[11px] text-status-ok"
        }
        AuthStatus::PendingQr => {
            "inline-flex items-center gap-1 rounded-full border border-status-warn/45 bg-warning-soft px-2 py-0.5 text-[11px] text-status-warn"
        }
        AuthStatus::Expired | AuthStatus::Unsupported => {
            "inline-flex items-center gap-1 rounded-full border border-status-danger/45 bg-danger-soft px-2 py-0.5 text-[11px] text-status-danger"
        }
        AuthStatus::Unauthenticated => {
            "inline-flex items-center gap-1 rounded-full border border-border bg-muted px-2 py-0.5 text-[11px] text-foreground"
        }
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

    let btn_subtle_xs = "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50";
    let btn_primary_xs = "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-2 text-[11.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50";

    rsx! {
        div {
            key: "acc-{acc_id}",
            class: "flex flex-col gap-2 rounded-lg border border-border bg-card px-3.5 py-3 text-card-foreground",
            "data-testid": "account-card-{acc_id}",
            div { class: "flex items-center justify-between gap-2",
                if let Some(val) = edit_val {
                    div { class: "flex flex-wrap items-center gap-2", style: "flex: 1;",
                        input {
                            class: "h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                            value: "{val}",
                            oninput: move |evt| {
                                editing_alias.set(Some((id_input.clone(), evt.value())));
                            },
                        }
                        button {
                            class: btn_primary_xs,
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
                    div { class: "flex flex-wrap items-center gap-1.5",
                        strong { "{acc.alias}" }
                        if acc.is_default {
                            span { class: "inline-flex items-center gap-1 rounded-full border border-status-ok/45 bg-accent-soft px-2 py-0.5 text-[11px] text-status-ok", "{c.acc_badge_default}" }
                        }
                    }
                }
                button {
                    class: btn_subtle_xs,
                    onclick: move |_| {
                        editing_alias.set(Some((id_edit_open.clone(), alias_orig.clone())));
                    },
                    "✎"
                }
            }

            if acc.remote_nickname.is_some() || acc.remote_uid.is_some() {
                div { class: "text-[11px] text-muted-foreground num",
                    "{acc.remote_nickname.as_deref().unwrap_or(\"\")} ({acc.remote_uid.as_deref().unwrap_or(\"-\")})"
                }
            }

            div { class: "flex flex-wrap items-center gap-1.5",
                if acc.platform == PublishPlatform::Bilibili {
                    span { class: "{auth_badge_class(acc.biliup_auth_status)}", "biliup: {acc.biliup_auth_status.as_str()}" }
                    span { class: "{auth_badge_class(acc.bili_cli_auth_status)}", "bilibili-cli: {acc.bili_cli_auth_status.as_str()}" }
                } else {
                    span { class: "{auth_badge_class(acc.douyin_cli_auth_status)}", "douyin-open-cli: {acc.douyin_cli_auth_status.as_str()}" }
                }
            }

            div { class: "flex flex-wrap items-center gap-2",
                if acc.platform == PublishPlatform::Bilibili {
                    button {
                        class: btn_primary_xs,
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
                        class: btn_subtle_xs,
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
                        class: btn_primary_xs,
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
                        class: btn_subtle_xs,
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
                    class: btn_subtle_xs,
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
                    class: btn_subtle_xs,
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
                div { class: "rounded-md border border-status-warn/40 bg-warning-soft px-2.5 py-2 text-xs text-foreground",
                    span { "{c.acc_confirm_delete}" }
                    div { class: "flex flex-wrap items-center gap-2", style: "margin-top: 6px;",
                        button {
                            class: "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-destructive/80 bg-destructive px-2 text-[11.5px] font-semibold text-white transition-colors hover:bg-destructive/90 disabled:cursor-not-allowed disabled:opacity-50",
                            onclick: move |_| {
                                ipc_del.send(MessageBody::DeletePublishAccount {
                                    account_id: id_del.clone(),
                                });
                                confirm_delete_id.set(None);
                            },
                            "{c.acc_btn_delete}"
                        }
                        button {
                            class: btn_subtle_xs,
                            onclick: move |_| confirm_delete_id.set(None),
                            IconX { size: 11 }
                        }
                    }
                }
            } else {
                div { class: "flex flex-wrap items-center gap-2",
                    button {
                        class: btn_subtle_xs,
                        onclick: move |_| confirm_delete_id.set(Some(id_del_arm.clone())),
                        "{c.acc_btn_delete}"
                    }
                }
            }
        }
    }
}
