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
            section { class: "adm-settings-card adm-plugins-detail-col", "data-testid": "plugin-detail-empty",
                p { class: "adm-settings-card-desc", "{p.select_prompt}" }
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
        div { class: "adm-plugins-detail-col", "data-testid": "plugin-detail-{pid}",
            // 1. Metadata & Capabilities Card
            section { class: "adm-settings-card",
                div { class: "adm-settings-card-head",
                    div {
                        h3 { class: "adm-settings-card-title",
                            span { "{plugin.name}" }
                            span { class: "adm-field-hint num", "v{plugin.version}" }
                        }
                        if !plugin.description.trim().is_empty() {
                            p { class: "adm-settings-card-desc", "{plugin.description}" }
                        }
                    }
                    label {
                        class: "adm-check-label",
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

                div { class: "adm-plugin-badges",
                    span { class: "{src_cls}", "{src_lbl}" }
                    span { class: "{rt_cls}", "{rt_lbl}" }
                    span { class: "{st_cls}", "{st_lbl}" }
                }

                div { class: "adm-plugin-meta-grid",
                    div { class: "adm-plugin-meta-item",
                        span { class: "adm-plugin-meta-label", "{p.lbl_id}" }
                        span { class: "adm-plugin-meta-value num", "{plugin.id}" }
                    }
                    div { class: "adm-plugin-meta-item",
                        span { class: "adm-plugin-meta-label", "{p.lbl_priority}" }
                        span { class: "adm-plugin-meta-value num", "{plugin.priority}" }
                    }
                    if !plugin.author.trim().is_empty() {
                        div { class: "adm-plugin-meta-item",
                            span { class: "adm-plugin-meta-label", "{p.lbl_author}" }
                            span { class: "adm-plugin-meta-value", "{plugin.author}" }
                        }
                    }
                    div { class: "adm-plugin-meta-item",
                        span { class: "adm-plugin-meta-label", "{p.lbl_capture_rule}" }
                        span { class: "adm-plugin-meta-value",
                            if plugin.has_capture_rule { "{p.capture_rule_yes}" } else { "{p.capture_rule_no}" }
                        }
                    }
                    if let Some(ref homepage) = plugin.homepage {
                        div { class: "adm-plugin-meta-item",
                            span { class: "adm-plugin-meta-label", "{p.lbl_homepage}" }
                            span { class: "adm-plugin-meta-value num", "{homepage}" }
                        }
                    }
                }

                if !plugin.capabilities.is_empty() {
                    div { class: "adm-field",
                        span { class: "adm-label", "{p.lbl_capabilities}" }
                        div { class: "adm-plugin-badges",
                            for cap in plugin.capabilities.iter() {
                                span { class: "adm-plugin-badge is-info", "{capability_label(p, *cap)}" }
                            }
                        }
                    }
                }

                if !plugin.host_patterns.is_empty() {
                    div { class: "adm-field",
                        span { class: "adm-label", "{p.lbl_host_patterns}" }
                        div { class: "adm-plugin-badges",
                            for pat in plugin.host_patterns.iter() {
                                span { class: "adm-plugin-badge num", "{pat}" }
                            }
                        }
                    }
                }
            }

            // 2. Diagnostic Error Box
            if let Some(ref diag) = plugin.last_diagnostic {
                section { class: "adm-plugin-diag-box", "data-testid": "plugin-diagnostic-box",
                    div { class: "adm-rule-title-line",
                        IconAlertTriangle { size: 15 }
                        span { "{p.diag_title}" }
                    }
                    pre { class: "adm-plugin-diag-pre", "{diag}" }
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
                section { class: "adm-settings-card", "data-testid": "plugin-no-settings",
                    h3 { class: "adm-settings-card-title",
                        IconSliders { size: 15 }
                        span { "{p.sec_settings}" }
                    }
                    p { class: "adm-field-hint", "{p.no_settings_schema}" }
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
        (p.perm_pending_badge, "adm-plugin-badge is-warn", p.perm_pending_desc)
    } else if is_builtin {
        (p.perm_builtin_badge, "adm-plugin-badge is-info", p.perm_builtin_desc)
    } else {
        (p.perm_approved_badge, "adm-plugin-badge is-ok", p.perm_approved_desc)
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
                "adm-settings-card adm-plugin-perm-card"
            } else {
                "adm-settings-card"
            },
            "data-testid": "plugin-permissions-panel",
            div { class: "adm-settings-card-head",
                h3 { class: "adm-settings-card-title",
                    IconShield { size: 15 }
                    span { "{p.perm_panel_title}" }
                }
                span { class: "{badge_cls}", "{badge_lbl}" }
            }
            p { class: "adm-settings-card-desc", "{desc}" }

            if let Some(ref net) = perms.network {
                if !net.domains.is_empty() {
                    div { class: "adm-plugin-perm-group", "data-testid": "perm-network-domains",
                        span { class: "adm-plugin-perm-title", "{p.perm_network_title}" }
                        span { class: "adm-field-hint", "{p.perm_network_desc}" }
                        div { class: "adm-plugin-badges",
                            for domain in net.domains.iter() {
                                span { class: "adm-plugin-badge num", "{domain}" }
                            }
                        }
                    }
                }
            }

            if let Some(ref fs) = perms.fs {
                if fs.plugin_data || fs.download_artifacts {
                    div { class: "adm-plugin-perm-group", "data-testid": "perm-fs-scopes",
                        span { class: "adm-plugin-perm-title", "{p.perm_fs_title}" }
                        ul { class: "adm-plugin-perm-list",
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
                    div { class: "adm-plugin-perm-group", "data-testid": "perm-process-programs",
                        span { class: "adm-plugin-perm-title", "{p.perm_process_title}" }
                        span { class: "adm-field-hint", "{p.perm_process_desc}" }
                        div { class: "adm-plugin-badges",
                            for prog in proc_perm.programs.iter() {
                                span { class: "adm-plugin-badge num", "{prog}" }
                            }
                        }
                    }
                }
            }

            if let Some(ref pub_perm) = perms.publish {
                if !pub_perm.platforms.is_empty() {
                    div { class: "adm-plugin-perm-group", "data-testid": "perm-publish-platforms",
                        span { class: "adm-plugin-perm-title", "{p.perm_publish_title}" }
                        span { class: "adm-field-hint", "{p.perm_publish_desc}" }
                        div { class: "adm-plugin-badges",
                            for plat in pub_perm.platforms.iter() {
                                span { class: "adm-plugin-badge num", "{plat}" }
                            }
                        }
                    }
                }
            }

            if can_approve || can_revoke {
                div { class: "adm-plugin-form-footer",
                    if can_revoke {
                        button {
                            class: "adm-btn adm-btn-danger-ghost",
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
                            class: "adm-btn adm-btn-primary",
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
