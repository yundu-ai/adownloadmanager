use adm_ipc::{
    MessageBody, PluginActionResultDto, PluginCapability, PluginFsPermissionDto,
    PluginNetworkPermissionDto, PluginPermissionsDto, PluginProcessPermissionDto,
    PluginPublishPermissionDto, PluginRuntimeKind, PluginSourceKind, PluginStatus,
    PluginSummaryDto, PluginsListPayload,
};
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::schema_form::{
    apply_bool_change, apply_field_change, extract_schema_fields, field_validation_errors,
    reset_to_defaults, SchemaFieldKind,
};
use crate::app::{IpcHandle, ShellRoot};
use crate::i18n::Language;
use crate::prefs::DesktopUiPrefs;
use crate::state::{ActiveView, ConnectionStatus, DesktopState, SettingsTab};

const DOUYIN_MANIFEST_JSON: &str =
    include_str!("../../../../../../plugins/builtin/douyin/manifest.json");

fn douyin_settings_schema() -> Value {
    let manifest: Value =
        serde_json::from_str(DOUYIN_MANIFEST_JSON).expect("builtin.douyin manifest parses");
    manifest
        .get("settings_schema")
        .cloned()
        .expect("builtin.douyin defines settings_schema")
}

fn sample_plugin(
    id: &str,
    source: PluginSourceKind,
    runtime: PluginRuntimeKind,
    status: PluginStatus,
    enabled: bool,
) -> PluginSummaryDto {
    PluginSummaryDto {
        id: id.to_string(),
        name: format!("Plugin {id}"),
        version: "1.0.0".to_string(),
        description: "Sample plugin description".to_string(),
        author: "ADM".to_string(),
        homepage: Some("https://example.com/plugin".to_string()),
        runtime,
        source,
        status,
        enabled,
        priority: 100,
        host_patterns: vec!["*.douyin.com".to_string()],
        capabilities: vec![PluginCapability::Capture],
        permissions: PluginPermissionsDto::default(),
        approved_permissions: None,
        needs_permission_approval: status == PluginStatus::PendingApproval,
        settings_schema: None,
        settings: json!({}),
        last_diagnostic: None,
        has_capture_rule: true,
    }
}

#[test]
fn extracts_real_douyin_draft202012_schema_fields_and_merges_current_values() {
    let schema = douyin_settings_schema();
    let current = json!({
        "filename_template": "{author}_{video_id}",
        "strip_hashtags": true,
        "max_filename_length": 160
    });

    let fields = extract_schema_fields(&schema, &current);
    assert_eq!(fields.len(), 5);

    let tpl = fields
        .iter()
        .find(|f| f.key == "filename_template")
        .expect("filename_template");
    assert_eq!(tpl.title, "Filename Template");
    assert!(tpl
        .description
        .as_deref()
        .unwrap_or("")
        .contains("{author}"));
    assert_eq!(
        tpl.kind,
        SchemaFieldKind::String {
            min_length: Some(1),
            max_length: Some(120),
        }
    );
    assert_eq!(tpl.default_value, json!("{author} - {description}"));
    assert_eq!(tpl.current_value, json!("{author}_{video_id}"));

    let strip_tags = fields
        .iter()
        .find(|f| f.key == "strip_hashtags")
        .expect("strip_hashtags");
    assert_eq!(strip_tags.kind, SchemaFieldKind::Boolean);
    assert_eq!(strip_tags.default_value, json!(false));
    assert_eq!(strip_tags.current_value, json!(true));

    let strip_at = fields
        .iter()
        .find(|f| f.key == "strip_at_prefix")
        .expect("strip_at_prefix");
    assert_eq!(strip_at.default_value, json!(true));
    assert_eq!(strip_at.current_value, json!(true));

    let max_len = fields
        .iter()
        .find(|f| f.key == "max_filename_length")
        .expect("max_filename_length");
    assert_eq!(
        max_len.kind,
        SchemaFieldKind::Integer {
            minimum: Some(24),
            maximum: Some(200),
        }
    );
    assert_eq!(max_len.default_value, json!(120));
    assert_eq!(max_len.current_value, json!(160));
}

#[test]
fn coerces_all_supported_field_types_and_resets_defaults_cleanly() {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "required": ["mode", "ratio"],
        "properties": {
            "enabled_flag": { "type": "boolean", "title": "Flag", "default": true },
            "mode": { "type": "string", "title": "Mode", "enum": ["fast", "balanced", "best"], "default": "balanced" },
            "template": { "type": "string", "title": "Template", "minLength": 2, "maxLength": 40, "default": "{title}" },
            "retries": { "type": "integer", "title": "Retries", "minimum": 0, "maximum": 10, "default": 3 },
            "ratio": { "type": "number", "title": "Ratio", "minimum": 0.5, "maximum": 4.0, "default": 1.5 }
        }
    });

    let mut settings = reset_to_defaults(&schema);
    assert_eq!(
        settings,
        json!({
            "enabled_flag": true,
            "mode": "balanced",
            "template": "{title}",
            "retries": 3,
            "ratio": 1.5
        })
    );

    let fields = extract_schema_fields(&schema, &settings);
    let by_key = |k: &str| fields.iter().find(|f| f.key == k).unwrap();

    assert!(by_key("mode").required);
    assert!(by_key("ratio").required);
    assert!(!by_key("retries").required);

    assert!(apply_field_change(&mut settings, by_key("enabled_flag"), "false"));
    assert_eq!(settings["enabled_flag"], json!(false));
    apply_bool_change(&mut settings, "enabled_flag", true);
    assert_eq!(settings["enabled_flag"], json!(true));
    assert!(!apply_field_change(&mut settings, by_key("enabled_flag"), "maybe"));

    assert!(apply_field_change(&mut settings, by_key("mode"), "best"));
    assert_eq!(settings["mode"], json!("best"));

    assert!(apply_field_change(&mut settings, by_key("template"), "{author}-{id}"));
    assert_eq!(settings["template"], json!("{author}-{id}"));

    assert!(apply_field_change(&mut settings, by_key("retries"), "7"));
    assert_eq!(settings["retries"], json!(7));
    assert!(!apply_field_change(&mut settings, by_key("retries"), "not-an-int"));
    assert_eq!(settings["retries"], json!(7));

    assert!(apply_field_change(&mut settings, by_key("ratio"), "2.25"));
    assert_eq!(settings["ratio"], json!(2.25));
    assert!(!apply_field_change(&mut settings, by_key("ratio"), "NaN"));
    assert_eq!(settings["ratio"], json!(2.25));

    let reset = reset_to_defaults(&schema);
    assert_eq!(reset["mode"], json!("balanced"));
    assert_eq!(reset["retries"], json!(3));
    assert_eq!(reset["ratio"], json!(1.5));

    let errors = vec![
        "/max_filename_length: 10 is less than the minimum of 24".to_string(),
        "/filename_template: \"\" is shorter than 1 character".to_string(),
    ];
    assert_eq!(
        field_validation_errors("max_filename_length", &errors),
        vec!["/max_filename_length: 10 is less than the minimum of 24"]
    );
    assert_eq!(
        field_validation_errors("filename_template", &errors),
        vec!["/filename_template: \"\" is shorter than 1 character"]
    );
    assert!(field_validation_errors("strip_hashtags", &errors).is_empty());
}

#[test]
fn reducer_handles_plugins_list_updates_and_action_results_including_validation_errors() {
    let mut state = DesktopState::default();
    let douyin = sample_plugin(
        "builtin.douyin",
        PluginSourceKind::Builtin,
        PluginRuntimeKind::Ts,
        PluginStatus::Active,
        true,
    );
    let pending = sample_plugin(
        "community.helper",
        PluginSourceKind::User,
        PluginRuntimeKind::Wasm,
        PluginStatus::PendingApproval,
        false,
    );

    // 1. PluginsList hydrates version, plugins, and auto-selects first plugin
    state.apply_message(MessageBody::PluginsList(PluginsListPayload {
        version: 2,
        plugins: vec![douyin.clone(), pending.clone()],
    }));
    assert_eq!(state.plugins.version, 2);
    assert_eq!(state.plugins.plugins.len(), 2);
    assert_eq!(
        state.plugins.selected_plugin_id.as_deref(),
        Some("builtin.douyin")
    );

    // 2. PluginActionResult failure retains plugin entry and stores validation errors
    state.apply_message(MessageBody::PluginActionResult(PluginActionResultDto {
        ok: false,
        plugin_id: Some("builtin.douyin".to_string()),
        message: Some("Schema validation failed".to_string()),
        validation_errors: vec!["/max_filename_length: 5 is less than the minimum of 24".into()],
        plugin: None,
    }));
    assert_eq!(state.plugins.last_action_ok, Some(false));
    assert_eq!(
        state.plugins.last_action_message.as_deref(),
        Some("Schema validation failed")
    );
    assert_eq!(state.plugins.last_validation_errors.len(), 1);
    assert_eq!(state.plugins.plugins.len(), 2);

    // 3. PluginActionResult success updates plugin in-place and clears validation errors
    let mut approved = pending.clone();
    approved.status = PluginStatus::Active;
    approved.enabled = true;
    approved.needs_permission_approval = false;
    state.apply_message(MessageBody::PluginActionResult(PluginActionResultDto {
        ok: true,
        plugin_id: Some("community.helper".to_string()),
        message: None,
        validation_errors: Vec::new(),
        plugin: Some(approved),
    }));
    assert_eq!(state.plugins.last_action_ok, Some(true));
    assert!(state.plugins.last_validation_errors.is_empty());
    let updated = state
        .plugins
        .plugins
        .iter()
        .find(|p| p.id == "community.helper")
        .unwrap();
    assert_eq!(updated.status, PluginStatus::Active);
    assert!(updated.enabled);

    // 4. PluginsUpdated preserves selection if present, resets if removed
    state.plugins.select_plugin("community.helper");
    state.apply_message(MessageBody::PluginsUpdated(PluginsListPayload {
        version: 3,
        plugins: vec![douyin],
    }));
    assert_eq!(state.plugins.version, 3);
    assert_eq!(
        state.plugins.selected_plugin_id.as_deref(),
        Some("builtin.douyin")
    );
}

#[derive(Clone)]
struct HarnessState(DesktopState);

impl PartialEq for HarnessState {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[component]
fn PluginsSsrHarness(initial: HarnessState) -> Element {
    let state = use_signal(move || initial.0.clone());
    rsx! {
        ShellRoot { state, ipc: IpcHandle::noop() }
    }
}

fn render_plugins_view(state: DesktopState) -> String {
    dioxus_ssr::render_element(rsx! {
        PluginsSsrHarness { initial: HarnessState(state) }
    })
}

#[test]
fn ssr_renders_plugins_tab_permission_review_and_douyin_schema_form_bilingually() {
    for lang in [Language::ZhCn, Language::En] {
        let prefs = DesktopUiPrefs {
            language: lang.code().to_string(),
            ..DesktopUiPrefs::default()
        };
        let mut state = DesktopState::from_prefs(prefs, false);
        state.set_connection_status(ConnectionStatus::Connected);
        state.ui.active_view = ActiveView::Settings;
        state.ui.active_settings_tab = SettingsTab::Plugins;

        let mut douyin = sample_plugin(
            "builtin.douyin",
            PluginSourceKind::Builtin,
            PluginRuntimeKind::Ts,
            PluginStatus::Active,
            true,
        );
        douyin.name = "Douyin Smart Naming".into();
        douyin.settings_schema = Some(douyin_settings_schema());
        douyin.settings = json!({
            "filename_template": "{author} - {description}",
            "strip_hashtags": true,
            "strip_at_prefix": true,
            "append_video_id": false,
            "max_filename_length": 120
        });

        let mut sensitive = sample_plugin(
            "community.media-helper",
            PluginSourceKind::UserOverride,
            PluginRuntimeKind::Wasm,
            PluginStatus::PendingApproval,
            false,
        );
        sensitive.capabilities = vec![
            PluginCapability::ResolveUrl,
            PluginCapability::DownloadHooks,
            PluginCapability::Publish,
        ];
        sensitive.permissions = PluginPermissionsDto {
            network: Some(PluginNetworkPermissionDto {
                domains: vec!["api.example.com".into()],
            }),
            fs: Some(PluginFsPermissionDto {
                plugin_data: true,
                download_artifacts: true,
            }),
            process: Some(PluginProcessPermissionDto {
                programs: vec!["ffmpeg".into()],
            }),
            publish: Some(PluginPublishPermissionDto {
                platforms: vec!["youtube".into()],
            }),
        };
        sensitive.last_diagnostic = Some("Waiting for explicit user approval".into());

        state.apply_message(MessageBody::PluginsList(PluginsListPayload {
            version: 5,
            plugins: vec![douyin, sensitive],
        }));
        state.plugins.last_validation_errors =
            vec!["/max_filename_length: 12 is less than the minimum of 24".into()];

        // 1. Built-in Douyin selected: renders schema form and validation error inline
        let douyin_html = render_plugins_view(state.clone());
        assert!(douyin_html.contains(r#"data-testid="settings-tab-plugins""#));
        assert!(douyin_html.contains(r#"data-testid="btn-reload-plugins""#));
        assert!(douyin_html.contains(r#"data-testid="btn-import-plugin-folder""#));
        assert!(douyin_html.contains(r#"data-testid="btn-import-plugin-zip""#));
        assert!(douyin_html.contains(r#"data-testid="plugin-item-builtin.douyin""#));
        assert!(douyin_html.contains(r#"data-testid="badge-runtime-builtin.douyin">TS<"#));
        assert!(douyin_html.contains(r#"data-testid="plugin-schema-form""#));
        assert!(douyin_html.contains(r#"data-testid="schema-field-filename_template""#));
        assert!(douyin_html.contains(r#"data-testid="schema-field-strip_hashtags""#));
        assert!(douyin_html.contains(r#"data-testid="schema-field-max_filename_length""#));
        assert!(douyin_html.contains(r#"data-testid="plugin-validation-errors""#));
        assert!(douyin_html.contains("12 is less than the minimum of 24"));

        // 2. Sensitive PendingApproval plugin selected: renders all 4 permission scopes + Approve button
        state.plugins.select_plugin("community.media-helper");
        let perm_html = render_plugins_view(state);
        assert!(perm_html.contains(r#"data-testid="plugin-diagnostic-box""#));
        assert!(perm_html.contains(r#"data-testid="plugin-permissions-panel""#));
        assert!(perm_html.contains(r#"data-testid="perm-network-domains""#));
        assert!(perm_html.contains("api.example.com"));
        assert!(perm_html.contains(r#"data-testid="perm-fs-scopes""#));
        assert!(perm_html.contains(r#"data-testid="perm-process-programs""#));
        assert!(perm_html.contains("ffmpeg"));
        assert!(perm_html.contains(r#"data-testid="perm-publish-platforms""#));
        assert!(perm_html.contains("youtube"));
        assert!(perm_html.contains(r#"data-testid="btn-approve-plugin-permissions""#));
    }
}
