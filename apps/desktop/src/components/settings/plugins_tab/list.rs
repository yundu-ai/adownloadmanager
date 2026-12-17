use adm_ipc::{
    MessageBody, PluginCapability, PluginRuntimeKind, PluginSourceKind, PluginStatus,
    SetPluginEnabledRequest,
};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::{tr, PluginsStrings};
use crate::icons::IconAlertTriangle;
use crate::state::DesktopState;

const BADGE_NEUTRAL: &str = "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-border bg-background text-muted-foreground";
const BADGE_OK: &str = "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-status-ok/40 bg-accent-soft text-status-ok";
const BADGE_WARN: &str = "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-status-warn/45 bg-warning-soft text-status-warn";
const BADGE_ERR: &str = "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-status-danger/45 bg-danger-soft text-status-danger";
const BADGE_INFO: &str = "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-status-info/40 bg-info-soft text-status-info";

pub fn source_badge(p: &PluginsStrings, source: PluginSourceKind) -> (&'static str, &'static str) {
    match source {
        PluginSourceKind::Builtin => (p.source_builtin, BADGE_INFO),
        PluginSourceKind::User => (p.source_user, BADGE_NEUTRAL),
        PluginSourceKind::UserOverride => (p.source_user_override, BADGE_WARN),
    }
}

pub fn runtime_badge(
    p: &PluginsStrings,
    runtime: PluginRuntimeKind,
) -> (&'static str, &'static str) {
    match runtime {
        PluginRuntimeKind::Declarative => (p.runtime_declarative, BADGE_NEUTRAL),
        PluginRuntimeKind::Js => (p.runtime_js, BADGE_NEUTRAL),
        PluginRuntimeKind::Ts => (p.runtime_ts, BADGE_INFO),
        PluginRuntimeKind::Wasm => (p.runtime_wasm, BADGE_INFO),
    }
}

pub fn status_badge(p: &PluginsStrings, status: PluginStatus) -> (&'static str, &'static str) {
    match status {
        PluginStatus::Active => (p.status_active, BADGE_OK),
        PluginStatus::Disabled => (p.status_disabled, BADGE_NEUTRAL),
        PluginStatus::PendingApproval => (p.status_pending_approval, BADGE_WARN),
        PluginStatus::Invalid => (p.status_invalid, BADGE_ERR),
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
        section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-3 min-w-0", "data-testid": "plugins-list",
            div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]", "{p.list_title}" }
                span { class: "text-[11px] text-muted-foreground px-1.5 py-px rounded-full bg-muted shrink-0 num", "{plugins.len()}" }
            }

            if plugins.is_empty() {
                div { class: "px-[11px] py-[9px] rounded-(--radius) border border-status-info/35 bg-info-soft text-xs leading-[1.48]", "data-testid": "plugins-empty-state",
                    strong { "{p.list_empty}" }
                    p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{p.list_empty_hint}" }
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
                                    "w-full text-left px-3 py-2.5 rounded-(--radius) border border-primary/55 bg-accent-soft flex flex-col gap-1.5 cursor-pointer transition-colors"
                                } else {
                                    "w-full text-left px-3 py-2.5 rounded-(--radius) border border-border bg-sidebar flex flex-col gap-1.5 cursor-pointer transition-colors hover:bg-sidebar-accent"
                                },
                                "data-testid": "plugin-item-{pid}",
                                onclick: move |_| {
                                    state.write().plugins.select_plugin(pid_select.clone());
                                },

                                div { class: "flex items-center justify-between gap-2",
                                    span { class: "text-[12.5px] font-semibold truncate",
                                        "{plugin.name} "
                                        span { class: "text-[11px] text-muted-foreground num", "v{plugin.version}" }
                                    }
                                    label {
                                        class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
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

                                span { class: "text-[11px] text-muted-foreground truncate num", "{plugin.id}" }

                                div { class: "flex items-center flex-wrap gap-[5px]",
                                    span { class: "{src_cls}", "data-testid": "badge-source-{pid}", "{src_lbl}" }
                                    span { class: "{rt_cls}", "data-testid": "badge-runtime-{pid}", "{rt_lbl}" }
                                    span { class: "{st_cls}", "data-testid": "badge-status-{pid}", "{st_lbl}" }
                                    if let Some(ref diag) = plugin.last_diagnostic {
                                        span {
                                            class: "{BADGE_ERR}",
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
