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

    rsx! {
        div { class: "adm-settings-pane", "data-testid": "settings-tab-proxy",
            // 1. Proxy Mode & PAC Script URL
            section { class: "adm-settings-card",
                div { class: "adm-settings-card-head",
                    h3 { class: "adm-settings-card-title",
                        IconGlobe { size: 15 }
                        span { "{t.sec_proxy_mode}" }
                    }
                    span { class: "adm-pill-info num", "data-testid": "resolved-proxy-badge",
                        "{t.lbl_resolved_proxy}: "
                        {if resolved_proxy.is_empty() { "direct" } else { resolved_proxy.as_str() }}
                    }
                }

                div { class: "adm-chip-group",
                    for (mode, label) in [
                        ("direct", t.proxy_direct),
                        ("system", t.proxy_system),
                        ("pac", t.proxy_pac),
                        ("manual", t.proxy_manual),
                    ] {
                        button {
                            key: "pm-{mode}",
                            class: if snap.proxy_mode == mode { "adm-chip is-active" } else { "adm-chip" },
                            "data-testid": "btn-proxy-mode-{mode}",
                            onclick: move |_| draft.write().proxy_mode = mode.to_string(),
                            "{label}"
                        }
                    }
                }

                div { class: "adm-field",
                    label { class: "adm-label", "{t.lbl_pac_url}" }
                    div { class: "adm-input-row",
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            placeholder: "http://127.0.0.1:7897/proxy.pac",
                            "data-testid": "inp-pac-url",
                            value: "{snap.proxy_pac_url}",
                            oninput: move |evt| draft.write().proxy_pac_url = evt.value(),
                        }
                        button {
                            class: "adm-btn adm-btn-subtle",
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
            section { class: "adm-settings-card", "data-testid": "sec-manual-proxy",
                h3 { class: "adm-settings-card-title", "{t.sec_manual_proxy}" }
                div { class: "adm-form-grid-3",
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_scheme}" }
                        select {
                            class: "adm-select",
                            "data-testid": "sel-manual-proxy-scheme",
                            value: "{snap.proxy_scheme}",
                            onchange: move |evt| draft.write().proxy_scheme = evt.value(),
                            option { value: "http", "HTTP" }
                            option { value: "https", "HTTPS" }
                            option { value: "socks5h", "SOCKS5H" }
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_host}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            placeholder: "127.0.0.1",
                            "data-testid": "inp-manual-proxy-host",
                            value: "{snap.proxy_host}",
                            oninput: move |evt| draft.write().proxy_host = evt.value(),
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_port}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            placeholder: "7897",
                            "data-testid": "inp-manual-proxy-port",
                            value: "{snap.proxy_port}",
                            oninput: move |evt| draft.write().proxy_port = evt.value(),
                        }
                    }
                }
                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_username}" }
                        input {
                            class: "adm-input",
                            r#type: "text",
                            value: "{snap.proxy_username}",
                            oninput: move |evt| draft.write().proxy_username = evt.value(),
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_password}" }
                        div { class: "adm-input-row",
                            input {
                                class: "adm-input",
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
                                    class: "adm-btn adm-btn-subtle adm-btn-xs",
                                    onclick: move |_| draft.write().proxy_password.clear(),
                                    "{t.btn_clear}"
                                }
                            }
                        }
                    }
                }
            }

            // 3. Per-Protocol Independent Proxies (HTTP / HTTPS / FTP / SOCKS5)
            section { class: "adm-settings-card", "data-testid": "sec-per-protocol-proxies",
                div {
                    h3 { class: "adm-settings-card-title", "{t.sec_per_protocol}" }
                    p { class: "adm-settings-card-desc", "{t.sec_per_protocol_desc}" }
                }
                div { class: "adm-proto-grid",
                    for proto in [ProtoKind::Http, ProtoKind::Https, ProtoKind::Ftp, ProtoKind::Socks5] {
                        {render_protocol_proxy_card(proto, &snap, draft, t)}
                    }
                }
            }

            // 4. Bypass List
            section { class: "adm-settings-card",
                div { class: "adm-field",
                    label { class: "adm-label", "{t.lbl_bypass_list}" }
                    textarea {
                        class: "adm-textarea num",
                        rows: "3",
                        placeholder: "localhost\n*.internal.corp",
                        "data-testid": "txt-proxy-bypass",
                        value: "{format_list_lines(&snap.proxy_bypass_list)}",
                        onchange: move |evt| {
                            draft.write().proxy_bypass_list = parse_list_tokens(&evt.value());
                        },
                        "{format_list_lines(&snap.proxy_bypass_list)}"
                    }
                    span { class: "adm-field-hint", "{t.hint_bypass_list}" }
                }
            }

            // 5. Live PAC / Proxy Route Evaluator Test
            section { class: "adm-settings-card", "data-testid": "sec-pac-tester",
                h3 { class: "adm-settings-card-title", "{t.sec_pac_tester}" }
                div { class: "adm-input-row",
                    input {
                        class: "adm-input num",
                        r#type: "text",
                        placeholder: "{t.ph_test_url}",
                        "data-testid": "inp-pac-test-url",
                        value: "{test_url}",
                        oninput: move |evt| test_url.set(evt.value()),
                    }
                    button {
                        class: "adm-btn adm-btn-primary",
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
                    span { class: "adm-field-hint", style: "color: var(--status-warning);",
                        "{t.route_unsaved_hint}"
                    }
                }
                if let Some(res) = route_result.read().as_ref() {
                    div { class: "adm-route-result", "data-testid": "pac-test-result",
                        div { class: "adm-form-row-between",
                            span { class: "adm-label", "{t.route_result_lbl}: {res.url}" }
                            if res.bypassed {
                                span { class: "adm-pill-warn", "{t.route_bypassed_badge}" }
                            }
                        }
                        if let Some(ref err) = res.error {
                            span { class: "adm-json-status is-err", "{err}" }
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

    rsx! {
        div {
            key: "proto-{slug}",
            class: "adm-proto-card",
            "data-testid": "proto-proxy-{slug}",
            div { class: "adm-form-row-between",
                span { style: "font-weight: 650; font-size: 12.5px;", "{kind.title()}" }
                if !spec.host.trim().is_empty() {
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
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
            div { class: "adm-input-row",
                select {
                    class: "adm-select adm-select-sm",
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
                    class: "adm-input adm-input-sm num",
                    r#type: "text",
                    placeholder: "{t.lbl_host}",
                    value: "{spec.host}",
                    oninput: move |evt| {
                        let v = evt.value();
                        update_proto_slot(&mut draft.write(), kind, |s| s.host = v);
                    },
                }
                input {
                    class: "adm-input adm-input-sm num",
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
            div { class: "adm-form-grid-2",
                input {
                    class: "adm-input adm-input-sm",
                    r#type: "text",
                    placeholder: "{t.lbl_username}",
                    value: "{spec.username}",
                    oninput: move |evt| {
                        let v = evt.value();
                        update_proto_slot(&mut draft.write(), kind, |s| s.username = v);
                    },
                }
                input {
                    class: "adm-input adm-input-sm",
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
