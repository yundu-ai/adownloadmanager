use adm_ipc::{
    MessageBody, PluginCapability, PluginRuntimeKind, PluginSourceKind, PluginStatus,
    SetPluginEnabledRequest,
};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::{tr, PluginsStrings};
use crate::icons::IconAlertTriangle;
use crate::state::DesktopState;

pub fn source_badge(p: &PluginsStrings, source: PluginSourceKind) -> (&'static str, &'static str) {
    match source {
        PluginSourceKind::Builtin => (p.source_builtin, "adm-plugin-badge is-info"),
        PluginSourceKind::User => (p.source_user, "adm-plugin-badge"),
        PluginSourceKind::UserOverride => (p.source_user_override, "adm-plugin-badge is-warn"),
    }
}

pub fn runtime_badge(
    p: &PluginsStrings,
    runtime: PluginRuntimeKind,
) -> (&'static str, &'static str) {
    match runtime {
        PluginRuntimeKind::Declarative => (p.runtime_declarative, "adm-plugin-badge"),
        PluginRuntimeKind::Js => (p.runtime_js, "adm-plugin-badge"),
        PluginRuntimeKind::Ts => (p.runtime_ts, "adm-plugin-badge is-info"),
        PluginRuntimeKind::Wasm => (p.runtime_wasm, "adm-plugin-badge is-info"),
    }
}

pub fn status_badge(p: &PluginsStrings, status: PluginStatus) -> (&'static str, &'static str) {
    match status {
        PluginStatus::Active => (p.status_active, "adm-plugin-badge is-ok"),
        PluginStatus::Disabled => (p.status_disabled, "adm-plugin-badge"),
        PluginStatus::PendingApproval => (p.status_pending_approval, "adm-plugin-badge is-warn"),
        PluginStatus::Invalid => (p.status_invalid, "adm-plugin-badge is-err"),
    }
}

pub fn capability_label(p: &PluginsStrings, cap: PluginCapability) -> &'static str {
    match cap {
        PluginCapability::Capture => p.cap_capture,
        PluginCapability::ResolveUrl => p.cap_resolve_url,
        PluginCapability::DownloadHooks => p.cap_download_hooks,
        PluginCapability::Publish => p.cap_publish,
        PluginCapability::Ui => p.cap_ui,
    }
}

#[component]
pub fn PluginList(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let plugins = snap.plugins.plugins.clone();
    let selected_id = snap
        .plugins
        .selected_plugin()
        .map(|pl| pl.id.clone());
    drop(snap);

    let p = tr(lang).plugins;

    rsx! {
        section { class: "adm-settings-card adm-plugins-list-col", "data-testid": "plugins-list",
            div { class: "adm-form-row-between",
                h3 { class: "adm-settings-card-title", "{p.list_title}" }
                span { class: "adm-nav-count num", "{plugins.len()}" }
            }

            if plugins.is_empty() {
                div { class: "adm-info-box", "data-testid": "plugins-empty-state",
                    strong { "{p.list_empty}" }
                    p { class: "adm-settings-card-desc", "{p.list_empty_hint}" }
                }
            } else {
                for plugin in plugins {
                    {
                        let pid = plugin.id.clone();
                        let pid_select = pid.clone();
                        let pid_toggle = pid.clone();
                        let is_selected = selected_id.as_deref() == Some(pid.as_str());
                        let toggle_disabled = matches!(
                            plugin.status,
                            PluginStatus::PendingApproval | PluginStatus::Invalid
                        );
                        let (src_lbl, src_cls) = source_badge(p, plugin.source);
                        let (rt_lbl, rt_cls) = runtime_badge(p, plugin.runtime);
                        let (st_lbl, st_cls) = status_badge(p, plugin.status);
                        let ipc_toggle = ipc.clone();

                        rsx! {
                            div {
                                key: "plugin-{pid}",
                                class: if is_selected {
                                    "adm-plugin-item is-selected"
                                } else {
                                    "adm-plugin-item"
                                },
                                "data-testid": "plugin-item-{pid}",
                                onclick: move |_| {
                                    state.write().plugins.select_plugin(pid_select.clone());
                                },

                                div { class: "adm-plugin-item-head",
                                    span { class: "adm-plugin-item-name",
                                        "{plugin.name} "
                                        span { class: "adm-field-hint num", "v{plugin.version}" }
                                    }
                                    label {
                                        class: "adm-check-label",
                                        title: if toggle_disabled { p.toggle_disabled_hint } else { p.toggle_enable_label },
                                        onclick: move |evt| evt.stop_propagation(),
                                        input {
                                            r#type: "checkbox",
                                            "data-testid": "toggle-plugin-{pid}",
                                            checked: plugin.enabled,
                                            disabled: toggle_disabled,
                                            onchange: move |evt| {
                                                ipc_toggle.send(MessageBody::SetPluginEnabled(
                                                    SetPluginEnabledRequest {
                                                        plugin_id: pid_toggle.clone(),
                                                        enabled: evt.checked(),
                                                    },
                                                ));
                                            },
                                        }
                                    }
                                }

                                span { class: "adm-plugin-item-id num", "{plugin.id}" }

                                div { class: "adm-plugin-badges",
                                    span { class: "{src_cls}", "data-testid": "badge-source-{pid}", "{src_lbl}" }
                                    span { class: "{rt_cls}", "data-testid": "badge-runtime-{pid}", "{rt_lbl}" }
                                    span { class: "{st_cls}", "data-testid": "badge-status-{pid}", "{st_lbl}" }
                                    if let Some(ref diag) = plugin.last_diagnostic {
                                        span {
                                            class: "adm-plugin-badge is-err",
                                            "data-testid": "badge-diag-{pid}",
                                            title: "{diag}",
                                            IconAlertTriangle { size: 11 }
                                            span { "{p.diag_indicator}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
