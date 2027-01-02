//! Settings Tab: Plugins management, dual-source badges, folder/Zip import, sensitive permission
//! approval/revocation, and JSON Schema Draft 2020-12 dynamic settings form.

use std::collections::HashMap;
use std::sync::Arc;

use adm_desktop_core::helpers::plugin_schema::{
    SchemaFieldKind, apply_field_change, build_raw_inputs, extract_schema_fields,
    merge_with_defaults,
};
use adm_ipc::{
    ApprovePluginPermissionsRequest, ImportPluginRequest, MessageBody, PluginSourceKind,
    PluginStatus, RevokePluginPermissionsRequest, SetPluginEnabledRequest,
    UpdatePluginSettingsRequest,
};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, Switch, TextInput, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, danger_button, field_row, hstack, muted_text, nav_item, primary_button,
    status_badge, subtle_button, title_text, vstack,
};

#[derive(Clone)]
pub struct PluginsTabState {
    pub import_path: Signal<TextEditor>,
    pub overwrite: Signal<bool>,
    pub tracked_plugin_id: Signal<String>,
    pub raw_inputs: Signal<HashMap<String, String>>,
    pub validation_errors: Signal<Vec<String>>,
}

impl PluginsTabState {
    pub fn new() -> Self {
        Self {
            import_path: Signal::new(TextEditor::new()),
            overwrite: Signal::new(true),
            tracked_plugin_id: Signal::new(String::new()),
            raw_inputs: Signal::new(HashMap::new()),
            validation_errors: Signal::new(Vec::new()),
        }
    }
}

impl Default for PluginsTabState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn plugins_tab_node(ctx: &AppCtx, local: &PluginsTabState) -> WidgetNode {
    let st = ctx.state.get();
    let ps = ctx.strings().plugins;
    let tokens = current_theme_tokens();

    let ipc_reload = ctx.ipc.clone();
    let host_dir = ctx.host.clone();
    let host_zip = ctx.host.clone();
    let ipc_dir = ctx.ipc.clone();
    let ipc_zip = ctx.ipc.clone();
    let ipc_path = ctx.ipc.clone();
    let ow_dir = local.overwrite.clone();
    let ow_zip = local.overwrite.clone();
    let ow_path = local.overwrite.clone();
    let path_sig = local.import_path.clone();

    let toolbar = card(
        vec![
            hstack(
                vec![
                    title_text(
                        format!(
                            "{} ({} {})",
                            ps.title,
                            st.plugins.plugins.len(),
                            ps.count_suffix
                        ),
                        13.5,
                    ),
                    subtle_button(ps.btn_reload, move || {
                        ipc_reload.send(MessageBody::ReloadPlugins);
                    }),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            muted_text(ps.subtitle),
            hstack(
                vec![
                    subtle_button(ps.btn_import_folder, move || {
                        if let Some(dir) = (host_dir.pick_folder)(ps.pick_folder_title) {
                            ipc_dir.send(MessageBody::ImportPlugin(ImportPluginRequest {
                                source_path: dir,
                                overwrite: ow_dir.get(),
                            }));
                        }
                    }),
                    subtle_button(ps.btn_import_zip, move || {
                        if let Some(zip) =
                            (host_zip.pick_open_file)(ps.pick_zip_title, "Zip", &["zip"])
                        {
                            ipc_zip.send(MessageBody::ImportPlugin(ImportPluginRequest {
                                source_path: zip,
                                overwrite: ow_zip.get(),
                            }));
                        }
                    }),
                    WidgetNode::component(
                        TextInput::new(local.import_path.clone())
                            .placeholder(ps.import_path_placeholder)
                            .clipboard(Arc::clone(&ctx.clipboard))
                            .width(220.0),
                    ),
                    primary_button(ps.btn_import_path, move || {
                        let p = path_sig.get().text.trim().to_string();
                        if !p.is_empty() {
                            ipc_path.send(MessageBody::ImportPlugin(ImportPluginRequest {
                                source_path: p,
                                overwrite: ow_path.get(),
                            }));
                            path_sig.set(TextEditor::new());
                        }
                    }),
                ],
                6.0,
                FlexAlign::Start,
            ),
        ],
        6.0,
    );

    let selected_id = st
        .plugins
        .selected_plugin_id
        .clone()
        .or_else(|| st.plugins.plugins.first().map(|p| p.id.clone()));

    let mut list_rows = vec![title_text(ps.list_title, 12.5)];
    if st.plugins.plugins.is_empty() {
        list_rows.push(muted_text(ps.list_empty));
    } else {
        for plugin in &st.plugins.plugins {
            let is_sel = selected_id.as_deref() == Some(plugin.id.as_str());
            let src_label = match plugin.source {
                PluginSourceKind::Builtin => ps.source_builtin,
                PluginSourceKind::User => ps.source_user,
                PluginSourceKind::UserOverride => ps.source_user_override,
                PluginSourceKind::DevLinked => "Dev",
            };
            let status_label = match plugin.status {
                PluginStatus::Active => ps.status_active,
                PluginStatus::Disabled => ps.status_disabled,
                PluginStatus::PendingApproval => ps.status_pending_approval,
                PluginStatus::Invalid
                | PluginStatus::Faulted
                | PluginStatus::DependencyError => ps.status_invalid,
                PluginStatus::Resolved | PluginStatus::Starting | PluginStatus::Stopping => {
                    ps.status_disabled
                }
            };
            let c = ctx.clone();
            let pid = plugin.id.clone();
            list_rows.push(nav_item(
                format!("{} [{src_label} · {status_label}]", plugin.name),
                is_sel,
                move || {
                    c.update_state(|s| s.plugins.selected_plugin_id = Some(pid.clone()));
                },
            ));
        }
    }
    let left_list = card(list_rows, 5.0);

    let detail = if let Some(plugin) = selected_id
        .as_deref()
        .and_then(|id| st.plugins.plugins.iter().find(|p| p.id == id))
    {
        if local.tracked_plugin_id.get() != plugin.id {
            local.tracked_plugin_id.set(plugin.id.clone());
            local.validation_errors.set(Vec::new());
            if let Some(ref schema) = plugin.settings_schema {
                local
                    .raw_inputs
                    .set(build_raw_inputs(schema, &plugin.settings));
            } else {
                local.raw_inputs.set(HashMap::new());
            }
        }

        let en_sig = Signal::new(plugin.enabled);
        let ipc_en = ctx.ipc.clone();
        let pid_en = plugin.id.clone();
        let mut d_items = vec![
            hstack(
                vec![
                    title_text(format!("{} v{}", plugin.name, plugin.version), 14.0),
                    WidgetNode::component(Switch::new(ps.toggle_enable_label, en_sig).on_change(
                        move |enabled| {
                            ipc_en.send(MessageBody::SetPluginEnabled(SetPluginEnabledRequest {
                                plugin_id: pid_en.clone(),
                                enabled,
                            }));
                        },
                    )),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            muted_text(plugin.description.clone()),
        ];

        // Sensitive Permission Review panel
        if plugin.permissions.has_sensitive_permissions() {
            let approved = !plugin.needs_permission_approval;
            let perm_badge = if approved {
                status_badge(ps.perm_approved_badge, tokens.status_success)
            } else {
                status_badge(ps.perm_pending_badge, tokens.status_warning)
            };
            let ipc_app = ctx.ipc.clone();
            let pid_app = plugin.id.clone();
            let ipc_rev = ctx.ipc.clone();
            let pid_rev = plugin.id.clone();
            let perm_btn = if approved {
                danger_button(ps.btn_revoke, move || {
                    ipc_rev.send(MessageBody::RevokePluginPermissions(
                        RevokePluginPermissionsRequest {
                            plugin_id: pid_rev.clone(),
                        },
                    ));
                })
            } else {
                primary_button(ps.btn_approve_enable, move || {
                    ipc_app.send(MessageBody::ApprovePluginPermissions(
                        ApprovePluginPermissionsRequest {
                            plugin_id: pid_app.clone(),
                        },
                    ));
                })
            };
            d_items.push(card(
                vec![
                    hstack(
                        vec![title_text(ps.perm_panel_title, 12.5), perm_badge],
                        6.0,
                        FlexAlign::SpaceBetween,
                    ),
                    perm_btn,
                ],
                6.0,
            ));
        }

        // Draft 2020-12 Dynamic Settings Schema Form
        if let Some(ref schema) = plugin.settings_schema {
            let merged = merge_with_defaults(schema, &plugin.settings);
            let fields = extract_schema_fields(schema, &merged);
            let mut form_nodes = vec![title_text(ps.sec_settings, 12.5)];
            let cur_inputs = local.raw_inputs.get();
            for field in &fields {
                let raw_val = cur_inputs.get(&field.key).cloned().unwrap_or_default();
                let key = field.key.clone();
                let inputs_sig = local.raw_inputs.clone();
                let ctrl = match &field.kind {
                    SchemaFieldKind::Boolean => {
                        let b = Signal::new(raw_val == "true");
                        WidgetNode::component(Switch::new(field.title.clone(), b).on_change(
                            move |checked| {
                                let mut m = inputs_sig.get();
                                m.insert(key.clone(), checked.to_string());
                                inputs_sig.set(m);
                            },
                        ))
                    }
                    SchemaFieldKind::Enum(vals) => {
                        let sel = Signal::new(raw_val);
                        let opts: Vec<SelectOption> = vals
                            .iter()
                            .map(|v| SelectOption::new(v.clone(), v.clone()))
                            .collect();
                        WidgetNode::component(Select::new(opts, sel).width(220.0).on_change(
                            move |v| {
                                let mut m = inputs_sig.get();
                                m.insert(key.clone(), v.to_string());
                                inputs_sig.set(m);
                            },
                        ))
                    }
                    _ => {
                        let ed = Signal::new(TextEditor::with_text(raw_val));
                        WidgetNode::component(
                            TextInput::new(ed)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(260.0)
                                .on_change(move |v| {
                                    let mut m = inputs_sig.get();
                                    m.insert(key.clone(), v.to_string());
                                    inputs_sig.set(m);
                                }),
                        )
                    }
                };
                form_nodes.push(field_row(field.title.clone(), ctrl));
            }
            for err in local.validation_errors.get() {
                form_nodes.push(body_text(err));
            }
            let ipc_save = ctx.ipc.clone();
            let pid_save = plugin.id.clone();
            let schema_save = schema.clone();
            let inputs_save = local.raw_inputs.clone();
            let errs_save = local.validation_errors.clone();
            form_nodes.push(primary_button(ps.btn_save_settings, move || {
                let mut val = merge_with_defaults(&schema_save, &serde_json::json!({}));
                let field_models = extract_schema_fields(&schema_save, &val);
                let raw_map = inputs_save.get();
                let mut errs = Vec::new();
                for fm in &field_models {
                    if let Some(raw) = raw_map.get(&fm.key)
                        && !apply_field_change(&mut val, fm, raw)
                    {
                        errs.push(format!("{}: invalid value '{raw}'", fm.title));
                    }
                }
                if errs.is_empty() {
                    errs_save.set(Vec::new());
                    ipc_save.send(MessageBody::UpdatePluginSettings(
                        UpdatePluginSettingsRequest {
                            plugin_id: pid_save.clone(),
                            settings: val,
                        },
                    ));
                } else {
                    errs_save.set(errs);
                }
            }));
            d_items.push(card(form_nodes, 6.0));
        } else {
            d_items.push(muted_text(ps.no_settings_schema));
        }

        if let Some(ref diag) = plugin.last_diagnostic {
            d_items.push(muted_text(format!("{}: {diag}", ps.diag_title)));
        }
        card(d_items, 8.0)
    } else {
        card(vec![muted_text(ps.select_prompt)], 6.0)
    };

    vstack(vec![toolbar, left_list, detail], 10.0)
}
