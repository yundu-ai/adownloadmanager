//! Creator Multi-Account Manager (`AccountsWorkbench`) supporting Bilibili and Douyin
//! `PublishAccount` instances, adapter login/refresh/logout, default switching, and `QrAuthModal`.

use std::sync::Arc;

use adm_ipc::{
    AuthStatus, CreatePublishAccountRequest, LogoutPublishAccountRequest, MessageBody,
    PublishAdapterKind, PublishPlatform, RefreshPublishAccountRequest,
    StartPublishAccountLoginRequest, UpdatePublishAccountRequest,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, Switch, TextInput, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, danger_button, hstack, muted_text, primary_button, scroll_vstack,
    status_badge, subtle_button, title_text, vstack,
};
use crate::ui::publish::qr_modal::QrAuthModal;

#[derive(Clone)]
pub struct AccountsWorkbench {
    pub ctx: AppCtx,
    platform: Signal<String>,
    alias: Signal<TextEditor>,
    set_default: Signal<bool>,
}

impl AccountsWorkbench {
    pub fn new(ctx: AppCtx) -> Self {
        Self {
            ctx,
            platform: Signal::new("bilibili".into()),
            alias: Signal::new(TextEditor::new()),
            set_default: Signal::new(false),
        }
    }
}

impl Component for AccountsWorkbench {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let cs = self.ctx.strings().creator;
        let tokens = current_theme_tokens();

        let platform_opts = vec![
            SelectOption::new("bilibili", cs.acc_platform_bili),
            SelectOption::new("douyin", cs.acc_platform_douyin),
        ];

        let ipc_add = self.ctx.ipc.clone();
        let plat_s = self.platform.clone();
        let alias_s = self.alias.clone();
        let def_s = self.set_default.clone();

        let create_card = card(
            vec![
                title_text(cs.acc_title, 15.0),
                muted_text(cs.acc_desc),
                hstack(
                    vec![
                        WidgetNode::component(
                            Select::new(platform_opts, self.platform.clone()).width(150.0),
                        ),
                        WidgetNode::component(
                            TextInput::new(self.alias.clone())
                                .placeholder(cs.acc_alias_placeholder)
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(220.0),
                        ),
                        WidgetNode::component(Switch::new(
                            cs.acc_set_default,
                            self.set_default.clone(),
                        )),
                        primary_button(cs.acc_btn_add, move || {
                            let alias = alias_s.get().text.trim().to_string();
                            if alias.is_empty() {
                                return;
                            }
                            let platform = if plat_s.get() == "douyin" {
                                PublishPlatform::Douyin
                            } else {
                                PublishPlatform::Bilibili
                            };
                            ipc_add.send(MessageBody::CreatePublishAccount(
                                CreatePublishAccountRequest {
                                    platform,
                                    alias,
                                    set_default: def_s.get(),
                                },
                            ));
                            ipc_add.send(MessageBody::ListPublishAccounts);
                            alias_s.set(TextEditor::new());
                        }),
                    ],
                    8.0,
                    FlexAlign::Start,
                ),
            ],
            8.0,
        );

        let mut list_nodes = Vec::new();
        if st.creator.publish_accounts.is_empty() {
            list_nodes.push(card(vec![muted_text(cs.acc_empty)], 6.0));
        } else {
            for acc in &st.creator.publish_accounts {
                let adapter = match acc.platform {
                    PublishPlatform::Bilibili => PublishAdapterKind::Biliup,
                    PublishPlatform::Douyin => PublishAdapterKind::DouyinOpenCli,
                };
                let auth_status = match acc.platform {
                    PublishPlatform::Bilibili => acc.biliup_auth_status,
                    PublishPlatform::Douyin => acc.douyin_cli_auth_status,
                };
                let auth_color = match auth_status {
                    AuthStatus::Authenticated => tokens.status_success,
                    AuthStatus::PendingQr => tokens.accent_primary,
                    AuthStatus::Expired | AuthStatus::Unsupported => tokens.status_danger,
                    AuthStatus::Unauthenticated => tokens.text_muted,
                };

                let mut badges = vec![
                    body_text(format!("{} · {}", acc.alias, acc.platform.as_str())),
                    status_badge(auth_status.as_str(), auth_color),
                ];
                if acc.is_default {
                    badges.push(status_badge(cs.acc_badge_default, tokens.accent_primary));
                }
                if let Some(ref nick) = acc.remote_nickname {
                    badges.push(muted_text(nick.clone()));
                }

                let id_login = acc.id.clone();
                let ipc_login = self.ctx.ipc.clone();
                let id_ref = acc.id.clone();
                let ipc_ref = self.ctx.ipc.clone();
                let id_def = acc.id.clone();
                let ipc_def = self.ctx.ipc.clone();
                let id_out = acc.id.clone();
                let ipc_out = self.ctx.ipc.clone();
                let id_del = acc.id.clone();
                let ipc_del = self.ctx.ipc.clone();

                let mut btns = vec![
                    primary_button(cs.acc_btn_qr_login, move || {
                        ipc_login.send(MessageBody::StartPublishAccountLogin(
                            StartPublishAccountLoginRequest {
                                account_id: id_login.clone(),
                                adapter,
                            },
                        ));
                    }),
                    subtle_button(cs.acc_btn_refresh, move || {
                        ipc_ref.send(MessageBody::RefreshPublishAccountStatus(
                            RefreshPublishAccountRequest {
                                account_id: id_ref.clone(),
                            },
                        ));
                    }),
                ];
                if !acc.is_default {
                    btns.push(subtle_button(cs.acc_set_default, move || {
                        ipc_def.send(MessageBody::UpdatePublishAccount(
                            UpdatePublishAccountRequest {
                                account_id: id_def.clone(),
                                alias: None,
                                is_default: Some(true),
                            },
                        ));
                    }));
                }
                btns.push(subtle_button(cs.acc_btn_logout, move || {
                    ipc_out.send(MessageBody::LogoutPublishAccount(
                        LogoutPublishAccountRequest {
                            account_id: id_out.clone(),
                            adapter: None,
                        },
                    ));
                }));
                btns.push(danger_button(cs.acc_btn_delete, move || {
                    ipc_del.send(MessageBody::DeletePublishAccount {
                        account_id: id_del.clone(),
                    });
                    ipc_del.send(MessageBody::ListPublishAccounts);
                }));

                list_nodes.push(card(
                    vec![
                        hstack(badges, 8.0, FlexAlign::Start),
                        hstack(btns, 6.0, FlexAlign::Start),
                    ],
                    6.0,
                ));
            }
        }

        let mut root_children = vec![create_card, scroll_vstack(list_nodes, 8.0, None)];
        if let Some(ev) = st.creator.active_qr_auth.clone() {
            root_children.push(WidgetNode::component(QrAuthModal::new(
                self.ctx.clone(),
                ev,
            )));
        }

        vstack(root_children, 10.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 10.0,
            })),
            flex_grow: Some(1.0),
            padding: Some(Insets::all(14.0)),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        })
    }
}
