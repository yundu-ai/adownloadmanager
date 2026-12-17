use adm_ipc::{AppSettings, ManualProxySpec, MessageBody, REDACTED_SECRET};
use dioxus::prelude::*;

use super::helpers::{
    format_list_lines, has_saved_password, normalize_optional_proxy_spec, parse_list_tokens,
    resolve_password_edit,
};
use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconGlobe, IconPlay};
use crate::state::DesktopState;
use crate::window_ops::pick_open_file;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProtoKind {
    Http,
    Https,
    Ftp,
    Socks5,
}

impl ProtoKind {
    fn slug(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Ftp => "ftp",
            Self::Socks5 => "socks5",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Http => "HTTP",
            Self::Https => "HTTPS",
            Self::Ftp => "FTP",
            Self::Socks5 => "SOCKS5",
        }
    }

    fn default_scheme(self) -> &'static str {
        match self {
            Self::Socks5 => "socks5h",
            _ => "http",
        }
    }
}

#[derive(Clone, Default)]
struct RouteEvalResult {
    url: String,
    resolved_route: String,
    bypassed: bool,
    error: Option<String>,
}

#[component]
pub fn ProxyTab(
    state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
    ipc: IpcHandle,
    is_dirty: bool,
) -> Element {
    let snap_state = state.read();
    let lang = snap_state.ui.language;
    let resolved_proxy = snap_state.resolved_proxy.clone();
    drop(snap_state);

    let t = tr(lang).settings;
    let snap = draft.read().clone();

    let mut test_url = use_signal(|| "https://example.com/file.zip".to_string());
    let mut testing = use_signal(|| false);
    let mut route_result = use_signal(|| Option::<RouteEvalResult>::None);

    let global_pw_saved = has_saved_password(&snap.proxy_password);
    let global_pw_display = if snap.proxy_password == REDACTED_SECRET {
        String::new()
    } else {
        snap.proxy_password.clone()
    };

    let ipc_test = ipc.clone();

    let card = "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]";
    let card_title = "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]";
    let field = "flex flex-col gap-[5px] min-w-0";
    let lbl = "text-[11.5px] font-semibold text-muted-foreground";
    let inp = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let inp_flex = "flex-1 min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let chip_idle = "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent";
    let chip_active = "h-7 px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors";
    let btn_subtle = "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_subtle_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_primary = "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:opacity-90 disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-proxy",
            // 1. Proxy Mode & PAC Script URL
            section { class: card,
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    h3 { class: card_title,
                        IconGlobe { size: 15 }
                        span { "{t.sec_proxy_mode}" }
                    }
                    span { class: "inline-flex items-center gap-1 h-6 px-2 rounded-full bg-info-soft text-status-info text-[11px] font-semibold num", "data-testid": "resolved-proxy-badge",
                        "{t.lbl_resolved_proxy}: "
                        {if resolved_proxy.is_empty() { "direct" } else { resolved_proxy.as_str() }}
                    }
                }

                div { class: "flex flex-wrap gap-1.5",
                    for (mode, label) in [
                        ("direct", t.proxy_direct),
                        ("system", t.proxy_system),
                        ("pac", t.proxy_pac),
                        ("manual", t.proxy_manual),
                    ] {
                        button {
                            key: "pm-{mode}",
                            class: if snap.proxy_mode == mode { chip_active } else { chip_idle },
                            "data-testid": "btn-proxy-mode-{mode}",
                            onclick: move |_| draft.write().proxy_mode = mode.to_string(),
                            "{label}"
                        }
                    }
                }

                div { class: field,
                    label { class: lbl, "{t.lbl_pac_url}" }
                    div { class: "flex items-center gap-1.5 w-full",
                        input {
                            class: "{inp_flex} num",
                            r#type: "text",
                            placeholder: "http://127.0.0.1:7897/proxy.pac",
                            "data-testid": "inp-pac-url",
                            value: "{snap.proxy_pac_url}",
                            oninput: move |evt| draft.write().proxy_pac_url = evt.value(),
                        }
                        button {
                            class: btn_subtle,
                            onclick: move |_| {
                                if let Some(p) = pick_open_file(t.lbl_pac_url, "PAC", &["pac", "js"]) {
                                    draft.write().proxy_pac_url = p.display().to_string();
                                }
                            },
                            "{t.btn_browse}"
                        }
                    }
                }
            }

            // 2. Global Manual Proxy (ADR-0005 redacted password safety)
            section { class: card, "data-testid": "sec-manual-proxy",
                h3 { class: card_title, "{t.sec_manual_proxy}" }
                div { class: "grid grid-cols-3 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_scheme}" }
                        select {
                            class: inp,
                            "data-testid": "sel-manual-proxy-scheme",
                            value: "{snap.proxy_scheme}",
                            onchange: move |evt| draft.write().proxy_scheme = evt.value(),
                            option { value: "http", "HTTP" }
                            option { value: "https", "HTTPS" }
                            option { value: "socks5h", "SOCKS5H" }
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_host}" }
                        input {
                            class: "{inp} num",
                            r#type: "text",
                            placeholder: "127.0.0.1",
                            "data-testid": "inp-manual-proxy-host",
                            value: "{snap.proxy_host}",
                            oninput: move |evt| draft.write().proxy_host = evt.value(),
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_port}" }
                        input {
                            class: "{inp} num",
                            r#type: "text",
                            placeholder: "7897",
                            "data-testid": "inp-manual-proxy-port",
                            value: "{snap.proxy_port}",
                            oninput: move |evt| draft.write().proxy_port = evt.value(),
                        }
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_username}" }
                        input {
                            class: inp,
                            r#type: "text",
                            value: "{snap.proxy_username}",
                            oninput: move |evt| draft.write().proxy_username = evt.value(),
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_password}" }
                        div { class: "flex items-center gap-1.5 w-full",
                            input {
                                class: inp_flex,
                                r#type: "password",
                                placeholder: if global_pw_saved { t.ph_password_redacted } else { "" },
                                "data-testid": "inp-manual-proxy-password",
                                value: "{global_pw_display}",
                                oninput: move |evt| {
                                    let val = evt.value();
                                    let mut d = draft.write();
                                    d.proxy_password = resolve_password_edit(&val, &d.proxy_password);
                                },
                            }
                            if global_pw_saved {
                                button {
                                    class: btn_subtle_xs,
                                    onclick: move |_| draft.write().proxy_password.clear(),
                                    "{t.btn_clear}"
                                }
                            }
                        }
                    }
                }
            }

            // 3. Per-Protocol Independent Proxies (HTTP / HTTPS / FTP / SOCKS5)
            section { class: card, "data-testid": "sec-per-protocol-proxies",
                div {
                    h3 { class: card_title, "{t.sec_per_protocol}" }
                    p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{t.sec_per_protocol_desc}" }
                }
                div { class: "grid grid-cols-1 lg:grid-cols-2 gap-2.5",
                    for proto in [ProtoKind::Http, ProtoKind::Https, ProtoKind::Ftp, ProtoKind::Socks5] {
                        {render_protocol_proxy_card(proto, &snap, draft, t)}
                    }
                }
            }

            // 4. Bypass List
            section { class: card,
                div { class: field,
                    label { class: lbl, "{t.lbl_bypass_list}" }
                    textarea {
                        class: "w-full min-w-0 px-[9px] py-[7px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] leading-[1.45] resize-y transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 num",
                        rows: "3",
                        placeholder: "localhost\n*.internal.corp",
                        "data-testid": "txt-proxy-bypass",
                        value: "{format_list_lines(&snap.proxy_bypass_list)}",
                        onchange: move |evt| {
                            draft.write().proxy_bypass_list = parse_list_tokens(&evt.value());
                        },
                        "{format_list_lines(&snap.proxy_bypass_list)}"
                    }
                    span { class: "text-[11px] text-muted-foreground", "{t.hint_bypass_list}" }
                }
            }

            // 5. Live PAC / Proxy Route Evaluator Test
            section { class: card, "data-testid": "sec-pac-tester",
                h3 { class: card_title, "{t.sec_pac_tester}" }
                div { class: "flex items-center gap-1.5 w-full",
                    input {
                        class: "{inp_flex} num",
                        r#type: "text",
                        placeholder: "{t.ph_test_url}",
                        "data-testid": "inp-pac-test-url",
                        value: "{test_url}",
                        oninput: move |evt| test_url.set(evt.value()),
                    }
                    button {
                        class: btn_primary,
                        disabled: *testing.read() || test_url.read().trim().is_empty(),
                        "data-testid": "btn-test-proxy-route",
                        onclick: move |_| {
                            let target = test_url.read().clone();
                            let ipc_c = ipc_test.clone();
                            testing.set(true);
                            spawn(async move {
                                let res = ipc_c.request(MessageBody::TestProxyRoute { url: target.clone() }).await;
                                testing.set(false);
                                match res {
                                    Ok(MessageBody::ProxyRouteTestResult {
                                        url,
                                        resolved_route,
                                        bypassed,
                                        error,
                                    }) => {
                                        route_result.set(Some(RouteEvalResult {
                                            url,
                                            resolved_route,
                                            bypassed,
                                            error,
                                        }));
                                    }
                                    Ok(MessageBody::Error { message, .. }) => {
                                        route_result.set(Some(RouteEvalResult {
                                            url: target,
                                            resolved_route: String::new(),
                                            bypassed: false,
                                            error: Some(message),
                                        }));
                                    }
                                    Err(err) => {
                                        route_result.set(Some(RouteEvalResult {
                                            url: target,
                                            resolved_route: String::new(),
                                            bypassed: false,
                                            error: Some(err),
                                        }));
                                    }
                                    _ => {}
                                }
                            });
                        },
                        IconPlay { size: 12 }
                        span { {if *testing.read() { t.testing_route } else { t.btn_test_route }} }
                    }
                }
                if is_dirty {
                    span { class: "text-[11px] text-muted-foreground", style: "color: var(--status-warning);",
                        "{t.route_unsaved_hint}"
                    }
                }
                if let Some(res) = route_result.read().as_ref() {
                    div { class: "px-3 py-2.5 rounded-(--radius) border border-border bg-sidebar flex flex-col gap-1.5", "data-testid": "pac-test-result",
                        div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                            span { class: lbl, "{t.route_result_lbl}: {res.url}" }
                            if res.bypassed {
                                span { class: "inline-flex items-center gap-1 min-h-[22px] px-[7px] py-px rounded-full bg-warning-soft text-status-warn border border-status-warn/35 text-[11px] font-semibold whitespace-nowrap shrink-0", "{t.route_bypassed_badge}" }
                            }
                        }
                        if let Some(ref err) = res.error {
                            span { class: "inline-flex items-center gap-1.5 px-[9px] py-[5px] rounded-sm text-[11.5px] font-semibold bg-danger-soft text-status-danger", "{err}" }
                        } else {
                            span { class: "num", style: "font-weight: 600;", "{res.resolved_route}" }
                        }
                    }
                }
            }
        }
    }
}

fn proto_slot(s: &AppSettings, kind: ProtoKind) -> Option<&ManualProxySpec> {
    match kind {
        ProtoKind::Http => s.per_protocol_proxies.http.as_ref(),
        ProtoKind::Https => s.per_protocol_proxies.https.as_ref(),
        ProtoKind::Ftp => s.per_protocol_proxies.ftp.as_ref(),
        ProtoKind::Socks5 => s.per_protocol_proxies.socks5.as_ref(),
    }
}

fn update_proto_slot(
    settings: &mut AppSettings,
    kind: ProtoKind,
    mutate: impl FnOnce(&mut ManualProxySpec),
) {
    let slot = match kind {
        ProtoKind::Http => &mut settings.per_protocol_proxies.http,
        ProtoKind::Https => &mut settings.per_protocol_proxies.https,
        ProtoKind::Ftp => &mut settings.per_protocol_proxies.ftp,
        ProtoKind::Socks5 => &mut settings.per_protocol_proxies.socks5,
    };
    let mut spec = slot.clone().unwrap_or_else(|| ManualProxySpec {
        scheme: kind.default_scheme().to_string(),
        ..Default::default()
    });
    mutate(&mut spec);
    *slot = normalize_optional_proxy_spec(spec);
}

fn render_protocol_proxy_card(
    kind: ProtoKind,
    snap: &AppSettings,
    mut draft: Signal<AppSettings>,
    t: &'static crate::i18n::SettingsStrings,
) -> Element {
    let slug = kind.slug();
    let spec = proto_slot(snap, kind).cloned().unwrap_or_else(|| ManualProxySpec {
        scheme: kind.default_scheme().to_string(),
        ..Default::default()
    });
    let pw_saved = has_saved_password(&spec.password);
    let pw_display = if spec.password == REDACTED_SECRET {
        String::new()
    } else {
        spec.password.clone()
    };

    let inp_sm = "w-full min-w-0 h-7 px-[7px] rounded-(--radius) border border-input bg-background text-foreground text-xs transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let inp_sm_flex = "flex-1 min-w-0 h-7 px-[7px] rounded-(--radius) border border-input bg-background text-foreground text-xs transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let btn_subtle_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        div {
            key: "proto-{slug}",
            class: "px-3 py-[11px] rounded-(--radius) border border-border bg-sidebar flex flex-col gap-2",
            "data-testid": "proto-proxy-{slug}",
            div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                span { style: "font-weight: 650; font-size: 12.5px;", "{kind.title()}" }
                if !spec.host.trim().is_empty() {
                    button {
                        class: btn_subtle_xs,
                        onclick: move |_| {
                            let mut d = draft.write();
                            match kind {
                                ProtoKind::Http => d.per_protocol_proxies.http = None,
                                ProtoKind::Https => d.per_protocol_proxies.https = None,
                                ProtoKind::Ftp => d.per_protocol_proxies.ftp = None,
                                ProtoKind::Socks5 => d.per_protocol_proxies.socks5 = None,
                            }
                        },
                        "{t.btn_clear}"
                    }
                }
            }
            div { class: "flex items-center gap-1.5 w-full",
                select {
                    class: inp_sm,
                    style: "width: 96px; flex: 0 0 96px;",
                    value: "{spec.scheme}",
                    onchange: move |evt| {
                        let v = evt.value();
                        update_proto_slot(&mut draft.write(), kind, |s| s.scheme = v);
                    },
                    option { value: "http", selected: spec.scheme == "http", "http" }
                    option { value: "https", selected: spec.scheme == "https", "https" }
                    option { value: "socks5h", selected: spec.scheme == "socks5h", "socks5h" }
                    option { value: "ftp", selected: spec.scheme == "ftp", "ftp" }
                }
                input {
                    class: "{inp_sm_flex} num",
                    r#type: "text",
                    placeholder: "{t.lbl_host}",
                    value: "{spec.host}",
                    oninput: move |evt| {
                        let v = evt.value();
                        update_proto_slot(&mut draft.write(), kind, |s| s.host = v);
                    },
                }
                input {
                    class: "{inp_sm} num",
                    style: "width: 74px; flex: 0 0 74px;",
                    r#type: "text",
                    placeholder: "{t.lbl_port}",
                    value: "{spec.port}",
                    oninput: move |evt| {
                        let v = evt.value();
                        update_proto_slot(&mut draft.write(), kind, |s| s.port = v);
                    },
                }
            }
            div { class: "grid grid-cols-2 gap-2.5",
                input {
                    class: inp_sm,
                    r#type: "text",
                    placeholder: "{t.lbl_username}",
                    value: "{spec.username}",
                    oninput: move |evt| {
                        let v = evt.value();
                        update_proto_slot(&mut draft.write(), kind, |s| s.username = v);
                    },
                }
                input {
                    class: inp_sm,
                    r#type: "password",
                    placeholder: if pw_saved { t.ph_password_redacted } else { t.lbl_password },
                    value: "{pw_display}",
                    oninput: move |evt| {
                        let v = evt.value();
                        update_proto_slot(&mut draft.write(), kind, |s| {
                            s.password = resolve_password_edit(&v, &s.password);
                        });
                    },
                }
            }
        }
    }
}
