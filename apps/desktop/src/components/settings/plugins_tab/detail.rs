use adm_ipc::{
    ApprovePluginPermissionsRequest, MessageBody, PluginSourceKind, PluginStatus, PluginSummaryDto,
    RevokePluginPermissionsRequest, SetPluginEnabledRequest,
};
use dioxus::prelude::*;

use super::list::{capability_label, runtime_badge, source_badge, status_badge};
use super::schema_form::PluginSchemaForm;
use crate::app::IpcHandle;
use crate::i18n::{tr, PluginsStrings};
use crate::icons::{IconAlertTriangle, IconCheck, IconShield, IconSliders};
use crate::state::DesktopState;

#[component]
pub fn PluginDetail(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let selected = snap.plugins.selected_plugin().cloned();
    drop(snap);

    let p = tr(lang).plugins;

    let Some(plugin) = selected else {
        return rsx! {
            section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-3 min-w-0", "data-testid": "plugin-detail-empty",
                p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{p.select_prompt}" }
            }
        };
    };

    let pid = plugin.id.clone();
    let (src_lbl, src_cls) = source_badge(p, plugin.source);
    let (rt_lbl, rt_cls) = runtime_badge(p, plugin.runtime);
    let (st_lbl, st_cls) = status_badge(p, plugin.status);
    let toggle_disabled = matches!(
        plugin.status,
        PluginStatus::PendingApproval | PluginStatus::Invalid
    );
    let show_permissions = plugin.permissions.has_sensitive_permissions()
        || plugin.needs_permission_approval
        || plugin
            .approved_permissions
            .as_ref()
            .is_some_and(|a| a.has_sensitive_permissions());

    let pid_toggle = pid.clone();
    let ipc_toggle = ipc.clone();

    rsx! {
        div { class: "flex flex-col gap-3 min-w-0", "data-testid": "plugin-detail-{pid}",
            // 1. Metadata & Capabilities Card
            section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]",
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    div {
                        h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]",
                            span { "{plugin.name}" }
                            span { class: "text-[11px] text-muted-foreground num", "v{plugin.version}" }
                        }
                        if !plugin.description.trim().is_empty() {
                            p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{plugin.description}" }
                        }
                    }
                    label {
                        class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                        title: if toggle_disabled { p.toggle_disabled_hint } else { p.toggle_enable_label },
                        input {
                            r#type: "checkbox",
                            "data-testid": "detail-toggle-plugin-{pid}",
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
                        span { "{p.toggle_enable_label}" }
                    }
                }

                div { class: "flex items-center flex-wrap gap-[5px]",
                    span { class: "{src_cls}", "{src_lbl}" }
                    span { class: "{rt_cls}", "{rt_lbl}" }
                    span { class: "{st_cls}", "{st_lbl}" }
                }

                div { class: "grid grid-cols-1 min-[961px]:grid-cols-2 gap-x-3 gap-y-2 px-[11px] py-[9px] rounded-(--radius) border border-border bg-sidebar",
                    div { class: "flex flex-col gap-0.5 min-w-0",
                        span { class: "text-[11px] text-muted-foreground", "{p.lbl_id}" }
                        span { class: "text-xs font-medium truncate num", "{plugin.id}" }
                    }
                    div { class: "flex flex-col gap-0.5 min-w-0",
                        span { class: "text-[11px] text-muted-foreground", "{p.lbl_priority}" }
                        span { class: "text-xs font-medium truncate num", "{plugin.priority}" }
                    }
                    if !plugin.author.trim().is_empty() {
                        div { class: "flex flex-col gap-0.5 min-w-0",
                            span { class: "text-[11px] text-muted-foreground", "{p.lbl_author}" }
                            span { class: "text-xs font-medium truncate", "{plugin.author}" }
                        }
                    }
                    div { class: "flex flex-col gap-0.5 min-w-0",
                        span { class: "text-[11px] text-muted-foreground", "{p.lbl_capture_rule}" }
                        span { class: "text-xs font-medium truncate",
                            if plugin.has_capture_rule { "{p.capture_rule_yes}" } else { "{p.capture_rule_no}" }
                        }
                    }
                    if let Some(ref homepage) = plugin.homepage {
                        div { class: "flex flex-col gap-0.5 min-w-0",
                            span { class: "text-[11px] text-muted-foreground", "{p.lbl_homepage}" }
                            span { class: "text-xs font-medium truncate num", "{homepage}" }
                        }
                    }
                }

                if !plugin.capabilities.is_empty() {
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        span { class: "text-[11.5px] font-semibold text-muted-foreground", "{p.lbl_capabilities}" }
                        div { class: "flex items-center flex-wrap gap-[5px]",
                            for cap in plugin.capabilities.iter() {
                                span { class: "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-status-info/40 bg-info-soft text-status-info", "{capability_label(p, *cap)}" }
                            }
                        }
                    }
                }

                if !plugin.host_patterns.is_empty() {
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        span { class: "text-[11.5px] font-semibold text-muted-foreground", "{p.lbl_host_patterns}" }
                        div { class: "flex items-center flex-wrap gap-[5px]",
                            for pat in plugin.host_patterns.iter() {
                                span { class: "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-border bg-background text-muted-foreground num", "{pat}" }
                            }
                        }
                    }
                }
            }

            // 2. Diagnostic Error Box
            if let Some(ref diag) = plugin.last_diagnostic {
                section { class: "px-3 py-2.5 rounded-(--radius) border border-status-danger/45 bg-danger-soft text-status-danger flex flex-col gap-[5px]", "data-testid": "plugin-diagnostic-box",
                    div { class: "flex items-center gap-[7px] flex-wrap text-[12.5px] font-semibold",
                        IconAlertTriangle { size: 15 }
                        span { "{p.diag_title}" }
                    }
                    pre { class: "m-0 font-mono text-[11.5px] whitespace-pre-wrap wrap-break-word", "{diag}" }
                }
            }

            // 3. Permission Review Panel
            if show_permissions {
                {render_permissions_panel(plugin.clone(), state, ipc.clone(), p)}
            }

            // 4. Draft 2020-12 Schema Settings Form
            if let Some(schema) = plugin.settings_schema.clone() {
                PluginSchemaForm {
                    key: "schema-form-{pid}",
                    state,
                    ipc,
                    plugin_id: pid.clone(),
                    schema,
                }
            } else {
                section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]", "data-testid": "plugin-no-settings",
                    h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]",
                        IconSliders { size: 15 }
                        span { "{p.sec_settings}" }
                    }
                    p { class: "text-[11px] text-muted-foreground", "{p.no_settings_schema}" }
                }
            }
        }
    }
}

fn render_permissions_panel(
    plugin: PluginSummaryDto,
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    p: &'static PluginsStrings,
) -> Element {
    let is_pending =
        plugin.needs_permission_approval || plugin.status == PluginStatus::PendingApproval;
    let is_builtin = plugin.source == PluginSourceKind::Builtin;
    let has_approved = plugin
        .approved_permissions
        .as_ref()
        .is_some_and(|a| a.has_sensitive_permissions());
    let can_approve = is_pending && plugin.status != PluginStatus::Invalid;
    let can_revoke = !is_builtin && (has_approved || (!is_pending && plugin.permissions.has_sensitive_permissions()));

    let (badge_lbl, badge_cls, desc) = if is_pending {
        (
            p.perm_pending_badge,
            "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-status-warn/45 bg-warning-soft text-status-warn",
            p.perm_pending_desc,
        )
    } else if is_builtin {
        (
            p.perm_builtin_badge,
            "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-status-info/40 bg-info-soft text-status-info",
            p.perm_builtin_desc,
        )
    } else {
        (
            p.perm_approved_badge,
            "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-status-ok/40 bg-accent-soft text-status-ok",
            p.perm_approved_desc,
        )
    };

    let perms = &plugin.permissions;
    let pid_approve = plugin.id.clone();
    let pid_revoke = plugin.id.clone();
    let ipc_approve = ipc.clone();
    let ipc_revoke = ipc;
    let approved_msg = p.action_permissions_approved;
    let revoked_msg = p.action_permissions_revoked;

    rsx! {
        section {
            class: if is_pending {
                "px-4 py-3.5 rounded-lg border border-status-warn/45 bg-warning-soft/55 text-card-foreground flex flex-col gap-[11px]"
            } else {
                "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]"
            },
            "data-testid": "plugin-permissions-panel",
            div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]",
                    IconShield { size: 15 }
                    span { "{p.perm_panel_title}" }
                }
                span { class: "{badge_cls}", "{badge_lbl}" }
            }
            p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{desc}" }

            if let Some(ref net) = perms.network {
                if !net.domains.is_empty() {
                    div { class: "px-2.5 py-2 rounded-(--radius) border border-border bg-card flex flex-col gap-[5px]", "data-testid": "perm-network-domains",
                        span { class: "text-xs font-semibold", "{p.perm_network_title}" }
                        span { class: "text-[11px] text-muted-foreground", "{p.perm_network_desc}" }
                        div { class: "flex items-center flex-wrap gap-[5px]",
                            for domain in net.domains.iter() {
                                span { class: "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-border bg-background text-muted-foreground num", "{domain}" }
                            }
                        }
                    }
                }
            }

            if let Some(ref fs) = perms.fs {
                if fs.plugin_data || fs.download_artifacts {
                    div { class: "px-2.5 py-2 rounded-(--radius) border border-border bg-card flex flex-col gap-[5px]", "data-testid": "perm-fs-scopes",
                        span { class: "text-xs font-semibold", "{p.perm_fs_title}" }
                        ul { class: "m-0 pl-4 list-disc text-[11.5px] text-foreground flex flex-col gap-0.5",
                            if fs.plugin_data {
                                li { "{p.perm_fs_plugin_data}" }
                            }
                            if fs.download_artifacts {
                                li { "{p.perm_fs_download_artifacts}" }
                            }
                        }
                    }
                }
            }

            if let Some(ref proc_perm) = perms.process {
                if !proc_perm.programs.is_empty() {
                    div { class: "px-2.5 py-2 rounded-(--radius) border border-border bg-card flex flex-col gap-[5px]", "data-testid": "perm-process-programs",
                        span { class: "text-xs font-semibold", "{p.perm_process_title}" }
                        span { class: "text-[11px] text-muted-foreground", "{p.perm_process_desc}" }
                        div { class: "flex items-center flex-wrap gap-[5px]",
                            for prog in proc_perm.programs.iter() {
                                span { class: "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-border bg-background text-muted-foreground num", "{prog}" }
                            }
                        }
                    }
                }
            }

            if let Some(ref pub_perm) = perms.publish {
                if !pub_perm.platforms.is_empty() {
                    div { class: "px-2.5 py-2 rounded-(--radius) border border-border bg-card flex flex-col gap-[5px]", "data-testid": "perm-publish-platforms",
                        span { class: "text-xs font-semibold", "{p.perm_publish_title}" }
                        span { class: "text-[11px] text-muted-foreground", "{p.perm_publish_desc}" }
                        div { class: "flex items-center flex-wrap gap-[5px]",
                            for plat in pub_perm.platforms.iter() {
                                span { class: "inline-flex items-center gap-1 text-[10.5px] font-semibold px-[7px] py-px rounded-full border border-border bg-background text-muted-foreground num", "{plat}" }
                            }
                        }
                    }
                }
            }

            if can_approve || can_revoke {
                div { class: "flex items-center justify-end gap-2 pt-1.5 border-t border-border",
                    if can_revoke {
                        button {
                            class: "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-transparent bg-transparent text-status-danger text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-danger-soft hover:border-status-danger/35 disabled:opacity-50 disabled:cursor-not-allowed",
                            "data-testid": "btn-revoke-plugin-permissions",
                            onclick: move |_| {
                                let pid = pid_revoke.clone();
                                let ipc_c = ipc_revoke.clone();
                                spawn(async move {
                                    match ipc_c
                                        .request(MessageBody::RevokePluginPermissions(
                                            RevokePluginPermissionsRequest { plugin_id: pid },
                                        ))
                                        .await
                                    {
                                        Ok(MessageBody::PluginActionResult(res))
                                            if res.ok && res.message.is_none() =>
                                        {
                                            state.write().plugins.last_action_message =
                                                Some(revoked_msg.to_string());
                                        }
                                        Err(err) => {
                                            let mut st = state.write();
                                            st.plugins.last_action_ok = Some(false);
                                            st.plugins.last_action_message = Some(err);
                                        }
                                        _ => {}
                                    }
                                });
                            },
                            span { "{p.btn_revoke}" }
                        }
                    }
                    if can_approve {
                        button {
                            class: "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:bg-primary/90 disabled:opacity-50 disabled:cursor-not-allowed",
                            "data-testid": "btn-approve-plugin-permissions",
                            onclick: move |_| {
                                let pid = pid_approve.clone();
                                let ipc_c = ipc_approve.clone();
                                spawn(async move {
                                    match ipc_c
                                        .request(MessageBody::ApprovePluginPermissions(
                                            ApprovePluginPermissionsRequest { plugin_id: pid },
                                        ))
                                        .await
                                    {
                                        Ok(MessageBody::PluginActionResult(res))
                                            if res.ok && res.message.is_none() =>
                                        {
                                            state.write().plugins.last_action_message =
                                                Some(approved_msg.to_string());
                                        }
                                        Err(err) => {
                                            let mut st = state.write();
                                            st.plugins.last_action_ok = Some(false);
                                            st.plugins.last_action_message = Some(err);
                                        }
                                        _ => {}
                                    }
                                });
                            },
                            IconCheck { size: 14 }
                            span { "{p.btn_approve_enable}" }
                        }
                    }
                }
            }
        }
    }
}
