//! Settings Tabs: Connection & Speed Limiter, Proxy & Live PAC Tester, Site Logins CRUD,
//! and Health Diagnostics & 5-Browser Native Messaging Host integration.

use std::sync::Arc;

use adm_desktop_core::helpers::settings::{parse_list_tokens, resolve_password_edit};
use adm_ipc::{AppSettings, MessageBody, REDACTED_SECRET, SiteLogin};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{NumberInput, Select, SelectOption, Switch, TextInput, TextInputMode};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, danger_button, field_row, hstack, muted_text, primary_button, status_badge,
    subtle_button, title_text, vstack,
};
use crate::ui::settings::fields::SettingsTextFields;

#[derive(Clone)]
pub struct NetworkTabsState {
    pub test_proxy_url: Signal<TextEditor>,
    pub login_host: Signal<TextEditor>,
    pub login_path: Signal<TextEditor>,
    pub login_user: Signal<TextEditor>,
    pub login_pass: Signal<TextEditor>,
}

impl NetworkTabsState {
    pub fn new() -> Self {
        Self {
            test_proxy_url: Signal::new(TextEditor::with_text("https://example.com/file.zip")),
            login_host: Signal::new(TextEditor::new()),
            login_path: Signal::new(TextEditor::with_text("/")),
            login_user: Signal::new(TextEditor::new()),
            login_pass: Signal::new(TextEditor::new()),
        }
    }
}

impl Default for NetworkTabsState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn connection_tab_node(ctx: &AppCtx, draft: &Signal<AppSettings>) -> WidgetNode {
    let ss = ctx.strings().settings;
    let d = draft.get();
    let conns = Signal::new(d.default_max_connections as f64);
    let d_c = draft.clone();
    let ftp_sig = Signal::new(d.ftp_data_mode.clone());
    let d_ftp = draft.clone();
    let ftp_opts = vec![
        SelectOption::new("auto", ss.ftp_auto),
        SelectOption::new("passive", ss.ftp_passive),
        SelectOption::new("active", ss.ftp_active),
    ];
    let lim_en = Signal::new(d.speed_limiter_enabled);
    let d_le = draft.clone();
    let lim_kbps = Signal::new(d.global_speed_limit_kbps as f64);
    let d_lk = draft.clone();

    vstack(
        vec![
            card(
                vec![
                    title_text(ss.sec_connections, 13.5),
                    hstack(
                        vec![
                            field_row(
                                ss.lbl_default_conns,
                                WidgetNode::component(
                                    NumberInput::new(conns, 1.0, 32.0)
                                        .step(1.0)
                                        .precision(0)
                                        .on_change(move |v| {
                                            let mut n = d_c.get();
                                            n.default_max_connections = v.clamp(1.0, 32.0) as usize;
                                            d_c.set(n);
                                        }),
                                ),
                            ),
                            field_row(
                                ss.lbl_ftp_mode,
                                WidgetNode::component(
                                    Select::new(ftp_opts, ftp_sig).width(180.0).on_change(
                                        move |v| {
                                            let mut n = d_ftp.get();
                                            n.ftp_data_mode = v.to_string();
                                            d_ftp.set(n);
                                        },
                                    ),
                                ),
                            ),
                        ],
                        12.0,
                        FlexAlign::Start,
                    ),
                ],
                8.0,
            ),
            card(
                vec![
                    title_text(ss.sec_limiter_quota, 13.5),
                    hstack(
                        vec![
                            WidgetNode::component(
                                Switch::new(ss.lbl_limiter_enabled, lim_en).on_change(move |v| {
                                    let mut n = d_le.get();
                                    n.speed_limiter_enabled = v;
                                    d_le.set(n);
                                }),
                            ),
                            field_row(
                                ss.lbl_limiter_kbps,
                                WidgetNode::component(
                                    NumberInput::new(lim_kbps, 0.0, 1_000_000.0)
                                        .step(128.0)
                                        .precision(0)
                                        .on_change(move |v| {
                                            let mut n = d_lk.get();
                                            n.global_speed_limit_kbps = v.max(0.0) as u64;
                                            d_lk.set(n);
                                        }),
                                ),
                            ),
                        ],
                        12.0,
                        FlexAlign::Start,
                    ),
                ],
                8.0,
            ),
        ],
        10.0,
    )
}

pub fn proxy_tab_node(
    ctx: &AppCtx,
    draft: &Signal<AppSettings>,
    local: &NetworkTabsState,
    fields: &SettingsTextFields,
) -> WidgetNode {
    let ss = ctx.strings().settings;
    let st = ctx.state.get();
    let d = draft.get();
    let tokens = ironside_widget::current_theme_tokens();

    let mode_sig = Signal::new(d.proxy_mode.clone());
    let d_mode = draft.clone();
    let mode_opts = vec![
        SelectOption::new("direct", ss.proxy_direct),
        SelectOption::new("system", ss.proxy_system),
        SelectOption::new("pac", ss.proxy_pac),
        SelectOption::new("manual", ss.proxy_manual),
    ];
    let pac_ed = fields.proxy_pac_url.clone();
    let d_pac = draft.clone();
    let host_ed = fields.proxy_host.clone();
    let d_host = draft.clone();
    let port_ed = fields.proxy_port.clone();
    let d_port = draft.clone();
    let bypass_ed = fields.proxy_bypass_list.clone();
    let d_byp = draft.clone();

    let ipc_test = ctx.ipc.clone();
    let url_test = local.test_proxy_url.clone();

    let mut tester_nodes = vec![
        title_text(ss.sec_pac_tester, 13.0),
        hstack(
            vec![
                WidgetNode::component(
                    TextInput::new(local.test_proxy_url.clone())
                        .placeholder(ss.ph_test_url)
                        .clipboard(Arc::clone(&ctx.clipboard))
                        .width(340.0),
                ),
                subtle_button(ss.btn_test_route, move || {
                    let url = url_test.get().text.trim().to_string();
                    if !url.is_empty() {
                        ipc_test.send(MessageBody::TestProxyRoute { url });
                    }
                }),
            ],
            8.0,
            FlexAlign::Start,
        ),
    ];
    if let Some(res) = ctx.async_results.proxy_route_test.get() {
        let mut line = vec![body_text(format!(
            "{}: {}",
            ss.route_result_lbl, res.resolved_route
        ))];
        if res.bypassed {
            line.push(status_badge(ss.route_bypassed_badge, tokens.status_warning));
        }
        tester_nodes.push(hstack(line, 8.0, FlexAlign::Start));
        if let Some(err) = res.error {
            tester_nodes.push(muted_text(err));
        }
    }

    vstack(
        vec![
            card(
                vec![
                    title_text(ss.sec_proxy_mode, 13.5),
                    muted_text(format!("{}: {}", ss.lbl_resolved_proxy, st.resolved_proxy)),
                    field_row(
                        ss.lbl_proxy_mode,
                        WidgetNode::component(
                            Select::new(mode_opts, mode_sig)
                                .width(200.0)
                                .on_change(move |v| {
                                    let mut n = d_mode.get();
                                    n.proxy_mode = v.to_string();
                                    d_mode.set(n);
                                }),
                        ),
                    ),
                    field_row(
                        ss.lbl_pac_url,
                        WidgetNode::component(
                            TextInput::new(pac_ed)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(420.0)
                                .on_change(move |v| {
                                    let mut n = d_pac.get();
                                    n.proxy_pac_url = v.to_string();
                                    d_pac.set(n);
                                }),
                        ),
                    ),
                    hstack(
                        vec![
                            field_row(
                                ss.lbl_host,
                                WidgetNode::component(
                                    TextInput::new(host_ed)
                                        .clipboard(Arc::clone(&ctx.clipboard))
                                        .width(240.0)
                                        .on_change(move |v| {
                                            let mut n = d_host.get();
                                            n.proxy_host = v.to_string();
                                            d_host.set(n);
                                        }),
                                ),
                            ),
                            field_row(
                                ss.lbl_port,
                                WidgetNode::component(
                                    TextInput::new(port_ed)
                                        .clipboard(Arc::clone(&ctx.clipboard))
                                        .width(100.0)
                                        .on_change(move |v| {
                                            let mut n = d_port.get();
                                            n.proxy_port = v.to_string();
                                            d_port.set(n);
                                        }),
                                ),
                            ),
                        ],
                        10.0,
                        FlexAlign::Start,
                    ),
                    field_row(
                        ss.lbl_bypass_list,
                        WidgetNode::component(
                            TextInput::new(bypass_ed)
                                .placeholder(ss.hint_bypass_list)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(420.0)
                                .on_change(move |v| {
                                    let mut n = d_byp.get();
                                    n.proxy_bypass_list = parse_list_tokens(v);
                                    d_byp.set(n);
                                }),
                        ),
                    ),
                ],
                8.0,
            ),
            card(tester_nodes, 6.0),
        ],
        10.0,
    )
}

pub fn site_logins_tab_node(
    ctx: &AppCtx,
    draft: &Signal<AppSettings>,
    local: &NetworkTabsState,
) -> WidgetNode {
    let ss = ctx.strings().settings;
    let d = draft.get();
    let d_add = draft.clone();
    let lh = local.login_host.clone();
    let lp = local.login_path.clone();
    let lu = local.login_user.clone();
    let lpw = local.login_pass.clone();

    let mut rows = vec![card(
        vec![
            title_text(ss.sec_site_logins, 13.5),
            muted_text(ss.sec_site_logins_desc),
            hstack(
                vec![
                    field_row(
                        ss.lbl_login_pattern,
                        WidgetNode::component(
                            TextInput::new(local.login_host.clone())
                                .placeholder("*.example.com")
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(150.0),
                        ),
                    ),
                    field_row(
                        ss.lbl_login_path_prefix,
                        WidgetNode::component(
                            TextInput::new(local.login_path.clone())
                                .placeholder(ss.ph_login_path_prefix)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(100.0),
                        ),
                    ),
                    field_row(
                        ss.lbl_username,
                        WidgetNode::component(
                            TextInput::new(local.login_user.clone())
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(110.0),
                        ),
                    ),
                    field_row(
                        ss.lbl_password,
                        WidgetNode::component(
                            TextInput::new(local.login_pass.clone())
                                .mode(TextInputMode::Password)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(110.0),
                        ),
                    ),
                ],
                6.0,
                FlexAlign::Start,
            ),
            primary_button(ss.btn_add, move || {
                let host = lh.get().text.trim().to_string();
                let user = lu.get().text.trim().to_string();
                if host.is_empty() || user.is_empty() {
                    return;
                }
                let mut n = d_add.get();
                let pwd = resolve_password_edit(&lpw.get().text, "");
                n.site_logins.push(SiteLogin {
                    pattern: host,
                    path_prefix: lp.get().text.trim().to_string(),
                    protocol: "http".into(),
                    username: user,
                    password: pwd,
                    domain: None,
                });
                d_add.set(n);
                lh.set(TextEditor::new());
                lu.set(TextEditor::new());
                lpw.set(TextEditor::new());
            }),
        ],
        6.0,
    )];

    if d.site_logins.is_empty() {
        rows.push(muted_text(ss.site_logins_empty));
    } else {
        for (idx, login) in d.site_logins.iter().enumerate() {
            let d_del = draft.clone();
            let pwd_hint = if login.password == REDACTED_SECRET || !login.password.is_empty() {
                ss.password_saved_badge
            } else {
                "—"
            };
            rows.push(card(
                vec![hstack(
                    vec![
                        body_text(format!(
                            "{}{} · {} ({pwd_hint})",
                            login.pattern, login.path_prefix, login.username
                        )),
                        danger_button(ss.btn_delete, move || {
                            let mut n = d_del.get();
                            if idx < n.site_logins.len() {
                                n.site_logins.remove(idx);
                            }
                            d_del.set(n);
                        }),
                    ],
                    8.0,
                    FlexAlign::SpaceBetween,
                )],
                4.0,
            ));
        }
    }

    vstack(rows, 8.0)
}
