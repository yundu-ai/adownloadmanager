use std::collections::BTreeMap;

use adm_ipc::{
    CaptureEnrichRequestDto, MessageBody, PluginSourceKind, PluginStatus, SiteRule,
    SubtitleProtocolKind,
};
use serde_json::json;
use tokio::time::Duration;

use crate::common::{build_test_zip, connect_ws, send_req, temp_test_dir};

use super::{
    approve_plugin_ws, enrich_capture_ws, find_plugin, import_plugin_ws, list_plugins_ws,
    next_config_updated_ws, reload_plugins_ws, revoke_plugin_ws, send_hello_ws,
    set_plugin_enabled_ws, spawn_isolated_plugin_daemon, write_js_plugin, TEST_TOKEN,
};

#[tokio::test]
async fn manifest_validation_marks_malformed_plugins_invalid_with_diagnostics() {
    let ctx = spawn_isolated_plugin_daemon("manifest_invalid").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    // 1. Bad plugin ID (uppercase / missing dot)
    write_js_plugin(
        &ctx.plugins_dir,
        "bad-id-pkg",
        &json!({
            "schema_version": 1,
            "id": "INVALID_PLUGIN_ID",
            "name": "Bad ID",
            "version": "1.0.0",
            "runtime": "declarative",
            "capabilities": ["capture"]
        }),
        None,
    );

    // 2. Missing entry for JS runtime
    write_js_plugin(
        &ctx.plugins_dir,
        "missing-entry-pkg",
        &json!({
            "schema_version": 1,
            "id": "community.missing-entry",
            "name": "Missing Entry",
            "version": "1.0.0",
            "runtime": "js",
            "capabilities": ["capture"]
        }),
        None,
    );

    // 3. Invalid settings_schema (non-object top-level type)
    write_js_plugin(
        &ctx.plugins_dir,
        "bad-settings-schema-pkg",
        &json!({
            "schema_version": 1,
            "id": "community.bad-settings-schema",
            "name": "Bad Settings Schema",
            "version": "1.0.0",
            "runtime": "declarative",
            "capabilities": ["capture"],
            "settings_schema": {
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "array"
            }
        }),
        None,
    );

    let list = reload_plugins_ws(&mut ws, &mut seq).await;

    for id in [
        "INVALID_PLUGIN_ID",
        "community.missing-entry",
        "community.bad-settings-schema",
    ] {
        let p = find_plugin(&list.plugins, id);
        assert_eq!(p.status, PluginStatus::Invalid, "expected Invalid for {id}");
        assert!(!p.enabled, "invalid plugin {id} must not be enabled");
        let diag = p
            .last_diagnostic
            .as_deref()
            .expect("invalid plugin must include readable diagnostic");
        assert!(!diag.trim().is_empty());

        let enable_res = set_plugin_enabled_ws(&mut ws, &mut seq, id, true).await;
        assert!(!enable_res.ok, "must not allow enabling invalid plugin {id}");
    }

    let bad_schema = find_plugin(&list.plugins, "community.bad-settings-schema");
    assert!(
        bad_schema
            .last_diagnostic
            .as_deref()
            .unwrap()
            .contains("settings_schema"),
        "expected settings_schema diagnostic, got {:?}",
        bad_schema.last_diagnostic
    );
}

#[tokio::test]
async fn dual_source_discovery_user_override_and_restore_builtin() {
    let ctx = spawn_isolated_plugin_daemon("dual_source").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    // Initial discovery loads builtin.douyin as Builtin + Active
    let initial = list_plugins_ws(&mut ws, &mut seq).await;
    let douyin = find_plugin(&initial.plugins, "builtin.douyin");
    assert_eq!(douyin.source, PluginSourceKind::Builtin);
    assert_eq!(douyin.status, PluginStatus::Active);
    assert!(douyin.enabled);

    let sample_req = || CaptureEnrichRequestDto {
        page_url: "https://www.douyin.com/video/7400000000000000001".into(),
        host: "www.douyin.com".into(),
        page_title: Some("抖音".into()),
        fields: BTreeMap::from([
            ("author".into(), Some("@Alice".into())),
            ("description".into(), Some("Sunset Clip".into())),
        ]),
        media: vec![adm_ipc::CaptureMediaCandidateDto {
            url: "https://v26.douyinvod.com/sunset.mp4".into(),
            kind: Some("mp4".into()),
            mime: Some("video/mp4".into()),
            ..Default::default()
        }],
        ..Default::default()
    };

    let builtin_out = enrich_capture_ws(&mut ws, &mut seq, sample_req()).await;
    assert_eq!(builtin_out.filename.as_deref(), Some("Alice - Sunset Clip.mp4"));

    // Drop user override at <data_dir>/plugins/builtin.douyin/ and reload
    let override_dir = write_js_plugin(
        &ctx.plugins_dir,
        "builtin.douyin",
        &json!({
            "schema_version": 1,
            "id": "builtin.douyin",
            "name": "Douyin Custom Override",
            "version": "9.9.9",
            "runtime": "js",
            "entry": "plugin.js",
            "priority": 100,
            "host_patterns": ["douyin.com", "*.douyin.com"],
            "capabilities": ["capture"]
        }),
        Some((
            "plugin.js",
            r#"function on_capture_enrich(req) { return { filename: "OVERRIDDEN_DOUYIN.mp4", tags: ["user-override"] }; }"#,
        )),
    );

    let after_override = reload_plugins_ws(&mut ws, &mut seq).await;
    let overridden = find_plugin(&after_override.plugins, "builtin.douyin");
    assert_eq!(overridden.source, PluginSourceKind::UserOverride);
    assert_eq!(overridden.status, PluginStatus::Active);
    assert_eq!(overridden.version, "9.9.9");

    let override_out = enrich_capture_ws(&mut ws, &mut seq, sample_req()).await;
    assert_eq!(
        override_out.filename.as_deref(),
        Some("OVERRIDDEN_DOUYIN.mp4")
    );
    assert!(override_out.tags.contains(&"user-override".to_string()));

    // Remove override directory and reload -> restores Builtin
    std::fs::remove_dir_all(&override_dir).unwrap();
    let restored_list = reload_plugins_ws(&mut ws, &mut seq).await;
    let restored = find_plugin(&restored_list.plugins, "builtin.douyin");
    assert_eq!(restored.source, PluginSourceKind::Builtin);
    assert_eq!(restored.status, PluginStatus::Active);

    let restored_out = enrich_capture_ws(&mut ws, &mut seq, sample_req()).await;
    assert_eq!(
        restored_out.filename.as_deref(),
        Some("Alice - Sunset Clip.mp4")
    );
}

#[tokio::test]
async fn import_local_dir_and_zip_succeed_while_zip_slip_is_rejected() {
    let ctx = spawn_isolated_plugin_daemon("import_zip").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;
    let staging = temp_test_dir("import_sources");

    // 1. Local directory import
    let local_src = write_js_plugin(
        &staging,
        "dir-pkg",
        &json!({
            "schema_version": 1,
            "id": "community.local-dir",
            "name": "Local Dir Plugin",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "index.js",
            "host_patterns": ["local.example.test"],
            "capabilities": ["capture"]
        }),
        Some((
            "index.js",
            r#"function on_capture_enrich() { return { filename: "from-local-dir.mp4" }; }"#,
        )),
    );

    let dir_res = import_plugin_ws(&mut ws, &mut seq, &local_src, false).await;
    assert!(dir_res.ok, "local dir import failed: {:?}", dir_res.message);
    assert_eq!(dir_res.plugin_id.as_deref(), Some("community.local-dir"));
    assert_eq!(
        dir_res.plugin.as_ref().unwrap().status,
        PluginStatus::Active
    );
    assert!(ctx.plugins_dir.join("community.local-dir/manifest.json").is_file());

    // Duplicate import without overwrite must fail, with overwrite must succeed
    let dup_res = import_plugin_ws(&mut ws, &mut seq, &local_src, false).await;
    assert!(!dup_res.ok);
    let overwrite_res = import_plugin_ws(&mut ws, &mut seq, &local_src, true).await;
    assert!(overwrite_res.ok);

    // 2. Valid Zip archive import (wrapped in a top-level folder)
    let zip_manifest = serde_json::to_vec(&json!({
        "schema_version": 1,
        "id": "community.zip-pkg",
        "name": "Zip Plugin",
        "version": "1.0.0",
        "runtime": "js",
        "entry": "plugin.js",
        "host_patterns": ["zip.example.test"],
        "capabilities": ["capture"]
    }))
    .unwrap();
    let zip_js = br#"function on_capture_enrich() { return { filename: "from-zip.mp4" }; }"#;
    let (valid_zip_bytes, _) = build_test_zip(&[
        ("zip-wrapper/manifest.json", &zip_manifest),
        ("zip-wrapper/plugin.js", zip_js),
    ]);
    let valid_zip_path = staging.join("valid-plugin.zip");
    std::fs::write(&valid_zip_path, valid_zip_bytes).unwrap();

    let zip_res = import_plugin_ws(&mut ws, &mut seq, &valid_zip_path, false).await;
    assert!(zip_res.ok, "valid zip import failed: {:?}", zip_res.message);
    assert_eq!(zip_res.plugin_id.as_deref(), Some("community.zip-pkg"));
    assert_eq!(
        zip_res.plugin.as_ref().unwrap().status,
        PluginStatus::Active
    );

    // 3. Zip Slip archive (`../evil.txt`) must be rejected cleanly without writing outside plugins dir
    let evil_manifest = serde_json::to_vec(&json!({
        "schema_version": 1,
        "id": "community.zip-slip",
        "name": "Evil Zip",
        "version": "1.0.0",
        "runtime": "declarative",
        "capabilities": ["capture"]
    }))
    .unwrap();
    let (slip_zip_bytes, _) = build_test_zip(&[
        ("manifest.json", &evil_manifest),
        ("../evil.txt", b"pwned"),
    ]);
    let slip_zip_path = staging.join("zip-slip.zip");
    std::fs::write(&slip_zip_path, slip_zip_bytes).unwrap();

    let slip_res = import_plugin_ws(&mut ws, &mut seq, &slip_zip_path, false).await;
    assert!(!slip_res.ok, "Zip Slip archive must be rejected");
    let err_msg = slip_res.message.unwrap_or_default().to_ascii_lowercase();
    assert!(
        err_msg.contains("traversal") || err_msg.contains("unsafe path"),
        "expected path traversal diagnostic, got: {err_msg}"
    );
    assert!(!ctx.data_dir.join("evil.txt").exists());
    assert!(!ctx.plugins_dir.join("evil.txt").exists());
    assert!(!ctx.plugins_dir.join("community.zip-slip").exists());
}

#[tokio::test]
async fn permission_state_machine_handles_zero_perm_approval_upgrade_and_revoke() {
    let ctx = spawn_isolated_plugin_daemon("perm_sm").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    // Zero-permission 3rd-party plugin activates automatically
    write_js_plugin(
        &ctx.plugins_dir,
        "community.zero-perm",
        &json!({
            "schema_version": 1,
            "id": "community.zero-perm",
            "name": "Zero Perm",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "host_patterns": ["zero.test"],
            "capabilities": ["capture"]
        }),
        Some(("plugin.js", "function on_capture_enrich() { return null; }")),
    );

    // Sensitive-permission 3rd-party plugin enters PendingApproval
    let sensitive_dir = write_js_plugin(
        &ctx.plugins_dir,
        "community.net-perm",
        &json!({
            "schema_version": 1,
            "id": "community.net-perm",
            "name": "Network Plugin",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "host_patterns": ["net.test"],
            "capabilities": ["resolve_url"],
            "permissions": {
                "network": { "domains": ["api.allowed.test"] }
            }
        }),
        Some(("plugin.js", "function on_resolve_url() { return null; }")),
    );

    let list = reload_plugins_ws(&mut ws, &mut seq).await;
    let zero = find_plugin(&list.plugins, "community.zero-perm");
    assert_eq!(zero.status, PluginStatus::Active);
    assert!(zero.enabled);
    assert!(!zero.needs_permission_approval);

    let net = find_plugin(&list.plugins, "community.net-perm");
    assert_eq!(net.status, PluginStatus::PendingApproval);
    assert!(!net.enabled);
    assert!(net.needs_permission_approval);

    // Cannot enable via SetPluginEnabled(true) before approval
    let blocked_enable = set_plugin_enabled_ws(&mut ws, &mut seq, "community.net-perm", true).await;
    assert!(!blocked_enable.ok);
    assert!(blocked_enable
        .message
        .unwrap_or_default()
        .to_ascii_lowercase()
        .contains("approval"));

    // Approve permissions -> Active
    let approved = approve_plugin_ws(&mut ws, &mut seq, "community.net-perm").await;
    assert!(approved.ok);
    let approved_summary = approved.plugin.unwrap();
    assert_eq!(approved_summary.status, PluginStatus::Active);
    assert!(approved_summary.enabled);
    assert!(!approved_summary.needs_permission_approval);
    assert_eq!(
        approved_summary
            .approved_permissions
            .as_ref()
            .and_then(|p| p.network.as_ref())
            .map(|n| n.domains.clone()),
        Some(vec!["api.allowed.test".to_string()])
    );

    // Upgrade manifest to add a new sensitive domain -> reverts to PendingApproval on reload
    std::fs::write(
        sensitive_dir.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "schema_version": 1,
            "id": "community.net-perm",
            "name": "Network Plugin",
            "version": "1.1.0",
            "runtime": "js",
            "entry": "plugin.js",
            "host_patterns": ["net.test"],
            "capabilities": ["resolve_url"],
            "permissions": {
                "network": { "domains": ["api.allowed.test", "api.new-domain.test"] }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let after_upgrade = reload_plugins_ws(&mut ws, &mut seq).await;
    let upgraded = find_plugin(&after_upgrade.plugins, "community.net-perm");
    assert_eq!(upgraded.status, PluginStatus::PendingApproval);
    assert!(!upgraded.enabled);
    assert!(upgraded.needs_permission_approval);

    // Approve upgraded permissions, then RevokePluginPermissions -> disabled + approval cleared
    let reapproved = approve_plugin_ws(&mut ws, &mut seq, "community.net-perm").await;
    assert!(reapproved.ok);
    assert_eq!(reapproved.plugin.unwrap().status, PluginStatus::Active);

    let revoked = revoke_plugin_ws(&mut ws, &mut seq, "community.net-perm").await;
    assert!(revoked.ok);
    let revoked_summary = revoked.plugin.unwrap();
    assert!(!revoked_summary.enabled);
    assert_eq!(revoked_summary.status, PluginStatus::PendingApproval);
    assert!(revoked_summary.needs_permission_approval);
    assert!(revoked_summary.approved_permissions.is_none());
}

#[tokio::test]
async fn legacy_site_rules_and_plugin_capture_rules_compile_into_welcome_and_config_updated() {
    let ctx = spawn_isolated_plugin_daemon("capture_rules").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut ws_sub = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    // 1. Welcome delivers compiled capture_rules including active builtin.douyin + legacy rules
    let (welcome_site_rules, welcome_capture_rules) = send_hello_ws(&mut ws, &mut seq).await;
    assert!(!welcome_site_rules.is_empty());
    assert!(
        welcome_capture_rules
            .iter()
            .any(|r| r.plugin_id == "builtin.douyin" && r.supports_enrich_hook),
        "Welcome capture_rules must include builtin.douyin"
    );

    // 2. ListSiteRules and ImportSiteRulesJson remain backward compatible and trigger ConfigUpdated
    seq += 1;
    let list_rep = send_req(&mut ws, seq, MessageBody::ListSiteRules).await;
    assert!(matches!(list_rep.body, MessageBody::SiteRulesList { .. }));

    let custom_legacy = vec![SiteRule {
        id: "legacy-custom-site".into(),
        name: "Legacy Custom Site".into(),
        host_patterns: vec!["legacy.example.org".into()],
        title_selector: Some("h1.title".into()),
        response_url_patterns: vec!["/api/video".into()],
        media_json_paths: vec!["data.url".into()],
        media_regexes: vec![],
        subtitle_url_patterns: vec![],
        subtitle_json_paths: vec![],
        subtitle_regexes: vec![],
        subtitle_protocol: SubtitleProtocolKind::Generic,
        enabled: true,
    }];
    let json_payload = serde_json::to_string(&custom_legacy).unwrap();

    seq += 1;
    let import_rep = send_req(
        &mut ws,
        seq,
        MessageBody::ImportSiteRulesJson { json: json_payload },
    )
    .await;
    match import_rep.body {
        MessageBody::SiteRulesList { rules, .. } => {
            assert_eq!(rules.len(), 1);
            assert_eq!(rules[0].id, "legacy-custom-site");
        }
        other => panic!("expected SiteRulesList, got {other:?}"),
    }

    let (pushed_site_rules, pushed_capture_rules) =
        next_config_updated_ws(&mut ws_sub, Duration::from_secs(3)).await;
    assert_eq!(pushed_site_rules.len(), 1);
    assert!(pushed_capture_rules
        .iter()
        .any(|r| r.plugin_id == "builtin.douyin"));
    assert!(pushed_capture_rules
        .iter()
        .any(|r| r.id == "legacy-custom-site" && r.plugin_id == "legacy.site_rule.legacy-custom-site"));

    // 3. Disabling builtin.douyin removes its Capture Rule from ConfigUpdated while keeping legacy rule
    let disable_res = set_plugin_enabled_ws(&mut ws, &mut seq, "builtin.douyin", false).await;
    assert!(disable_res.ok);

    let (_, after_disable_rules) =
        next_config_updated_ws(&mut ws_sub, Duration::from_secs(3)).await;
    assert!(
        !after_disable_rules
            .iter()
            .any(|r| r.plugin_id == "builtin.douyin"),
        "disabled plugin capture rule must be removed from ConfigUpdated"
    );
    assert!(after_disable_rules
        .iter()
        .any(|r| r.id == "legacy-custom-site"));
}
