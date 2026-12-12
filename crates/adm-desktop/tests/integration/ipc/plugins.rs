use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_desktop::ipc_client::{AdmWsClient, WsClientConfig, WsEvent};
use adm_desktop::state::DesktopState;
use adm_ipc::{
    ApprovePluginPermissionsRequest, ImportPluginRequest, MessageBody, PluginRuntimeKind,
    PluginSourceKind, PluginStatus, RevokePluginPermissionsRequest, SetPluginEnabledRequest,
    UpdatePluginSettingsRequest,
};
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_plugins_e2e_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn ws_e2e_hydrates_douyin_plugin_validates_settings_and_runs_permission_approval_lifecycle() {
    let dir = temp_test_dir("lifecycle");
    let token = "desktop-plugins-e2e-token-0123456789abcdef";
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.clone(),
        token.to_string(),
        addr.port(),
        store,
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();
    // Ensure plugin registry and user data remain strictly isolated in the temp directory.
    mgr.set_data_dir(dir.clone());

    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });

    let (client, mut event_rx) = AdmWsClient::start(WsClientConfig::with_token(addr.port(), token));
    let mut state = DesktopState::default();

    // 1. Initial hydration automatically sends `ListPlugins` and loads `builtin.douyin`.
    let mut saw_plugins = false;
    timeout(Duration::from_secs(5), async {
        while !saw_plugins {
            let ev = event_rx.recv().await.expect("WS event stream open");
            if let WsEvent::Message(msg) = ev {
                if matches!(msg, MessageBody::PluginsList(_)) {
                    saw_plugins = true;
                }
                state.apply_message(msg);
            }
        }
    })
    .await
    .expect("initial hydration should deliver PluginsList");

    let douyin = state
        .plugins
        .plugins
        .iter()
        .find(|p| p.id == "builtin.douyin")
        .expect("builtin.douyin should be hydrated");
    assert_eq!(douyin.source, PluginSourceKind::Builtin);
    assert_eq!(douyin.runtime, PluginRuntimeKind::Js);
    assert_eq!(douyin.status, PluginStatus::Active);
    assert!(douyin.enabled);
    assert!(douyin.settings_schema.is_some());

    // 2. Toggle enabled state off and back on via SetPluginEnabled.
    let disabled_reply = client
        .request(MessageBody::SetPluginEnabled(SetPluginEnabledRequest {
            plugin_id: "builtin.douyin".into(),
            enabled: false,
        }))
        .await
        .expect("SetPluginEnabled(false) reply");
    state.apply_message(disabled_reply.clone());
    match disabled_reply {
        MessageBody::PluginActionResult(res) => {
            assert!(res.ok);
            let p = res.plugin.expect("updated plugin returned");
            assert_eq!(p.status, PluginStatus::Disabled);
            assert!(!p.enabled);
        }
        other => panic!("expected PluginActionResult, got {other:?}"),
    }

    let enabled_reply = client
        .request(MessageBody::SetPluginEnabled(SetPluginEnabledRequest {
            plugin_id: "builtin.douyin".into(),
            enabled: true,
        }))
        .await
        .expect("SetPluginEnabled(true) reply");
    state.apply_message(enabled_reply.clone());
    assert!(matches!(
        enabled_reply,
        MessageBody::PluginActionResult(ref r)
            if r.ok && r.plugin.as_ref().is_some_and(|p| p.status == PluginStatus::Active && p.enabled)
    ));

    // 3. Save valid Douyin settings via UpdatePluginSettings and verify persistence.
    let valid_settings = json!({
        "filename_template": "{author}_{description}",
        "strip_hashtags": true,
        "strip_at_prefix": false,
        "append_video_id": true,
        "max_filename_length": 140
    });
    let save_ok = client
        .request(MessageBody::UpdatePluginSettings(
            UpdatePluginSettingsRequest {
                plugin_id: "builtin.douyin".into(),
                settings: valid_settings.clone(),
            },
        ))
        .await
        .expect("UpdatePluginSettings valid reply");
    state.apply_message(save_ok.clone());
    match save_ok {
        MessageBody::PluginActionResult(res) => {
            assert!(res.ok, "valid settings should succeed: {res:?}");
            assert!(res.validation_errors.is_empty());
            let saved = res.plugin.expect("updated plugin").settings;
            assert_eq!(saved["filename_template"], json!("{author}_{description}"));
            assert_eq!(saved["strip_hashtags"], json!(true));
            assert_eq!(saved["max_filename_length"], json!(140));
        }
        other => panic!("expected PluginActionResult, got {other:?}"),
    }

    // 4. Save invalid Douyin settings and verify Draft 2020-12 validation errors are returned.
    let invalid_settings = json!({
        "filename_template": "",
        "strip_hashtags": true,
        "strip_at_prefix": true,
        "append_video_id": false,
        "max_filename_length": 5
    });
    let save_err = client
        .request(MessageBody::UpdatePluginSettings(
            UpdatePluginSettingsRequest {
                plugin_id: "builtin.douyin".into(),
                settings: invalid_settings,
            },
        ))
        .await
        .expect("UpdatePluginSettings invalid reply");
    state.apply_message(save_err.clone());
    match save_err {
        MessageBody::PluginActionResult(res) => {
            assert!(!res.ok);
            assert!(
                !res.validation_errors.is_empty(),
                "expected field-level validation errors"
            );
            assert!(res
                .validation_errors
                .iter()
                .any(|e| e.contains("filename_template") || e.contains("max_filename_length")));
        }
        other => panic!("expected PluginActionResult, got {other:?}"),
    }
    assert_eq!(state.plugins.last_action_ok, Some(false));
    assert!(!state.plugins.last_validation_errors.is_empty());

    // 5. Import a sensitive-permission user plugin from a temp folder -> enters PendingApproval.
    let pkg_dir = dir.join("staged_sensitive_plugin");
    std::fs::create_dir_all(&pkg_dir).unwrap();
    let manifest = json!({
        "schema_version": 1,
        "id": "community.sensitive-demo",
        "name": "Sensitive Demo Plugin",
        "version": "1.0.0",
        "description": "Third-party plugin declaring sensitive permissions for E2E test",
        "author": "Test Suite",
        "runtime": "js",
        "entry": "plugin.js",
        "priority": 10,
        "host_patterns": ["media.example.test"],
        "capabilities": ["download_hooks"],
        "permissions": {
            "network": { "domains": ["api.example.test"] },
            "fs": { "plugin_data": true, "download_artifacts": true },
            "process": { "programs": ["ffmpeg"] },
            "publish": { "platforms": ["youtube"] }
        }
    });
    std::fs::write(
        pkg_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    std::fs::write(
        pkg_dir.join("plugin.js"),
        "function before_download(req) { return {}; }\n",
    )
    .unwrap();

    let import_reply = client
        .request(MessageBody::ImportPlugin(ImportPluginRequest {
            source_path: pkg_dir.display().to_string(),
            overwrite: true,
        }))
        .await
        .expect("ImportPlugin reply");
    state.apply_message(import_reply.clone());
    match import_reply {
        MessageBody::PluginActionResult(res) => {
            assert!(res.ok, "import should succeed: {res:?}");
            let imported = res.plugin.expect("imported plugin summary");
            assert_eq!(imported.id, "community.sensitive-demo");
            assert_eq!(imported.source, PluginSourceKind::User);
            assert_eq!(imported.status, PluginStatus::PendingApproval);
            assert!(!imported.enabled);
            assert!(imported.needs_permission_approval);
            assert!(imported.permissions.has_sensitive_permissions());
        }
        other => panic!("expected PluginActionResult, got {other:?}"),
    }

    // Attempting to enable before explicit approval must fail.
    let blocked = client
        .request(MessageBody::SetPluginEnabled(SetPluginEnabledRequest {
            plugin_id: "community.sensitive-demo".into(),
            enabled: true,
        }))
        .await
        .expect("SetPluginEnabled before approval reply");
    assert!(matches!(
        blocked,
        MessageBody::PluginActionResult(ref r) if !r.ok
    ));

    // 6. Approve permissions -> becomes Active & enabled.
    let approve_reply = client
        .request(MessageBody::ApprovePluginPermissions(
            ApprovePluginPermissionsRequest {
                plugin_id: "community.sensitive-demo".into(),
            },
        ))
        .await
        .expect("ApprovePluginPermissions reply");
    state.apply_message(approve_reply.clone());
    match approve_reply {
        MessageBody::PluginActionResult(res) => {
            assert!(res.ok);
            let p = res.plugin.expect("approved plugin");
            assert_eq!(p.status, PluginStatus::Active);
            assert!(p.enabled);
            assert!(!p.needs_permission_approval);
            assert!(p.approved_permissions.is_some());
        }
        other => panic!("expected PluginActionResult, got {other:?}"),
    }

    // 7. Revoke permissions -> returns to PendingApproval & disabled.
    let revoke_reply = client
        .request(MessageBody::RevokePluginPermissions(
            RevokePluginPermissionsRequest {
                plugin_id: "community.sensitive-demo".into(),
            },
        ))
        .await
        .expect("RevokePluginPermissions reply");
    state.apply_message(revoke_reply.clone());
    match revoke_reply {
        MessageBody::PluginActionResult(res) => {
            assert!(res.ok);
            let p = res.plugin.expect("revoked plugin");
            assert_eq!(p.status, PluginStatus::PendingApproval);
            assert!(!p.enabled);
            assert!(p.needs_permission_approval);
            assert!(p.approved_permissions.is_none());
        }
        other => panic!("expected PluginActionResult, got {other:?}"),
    }

    // 8. ReloadPlugins preserves both Douyin persisted settings and user plugin state.
    let reload_reply = client
        .request(MessageBody::ReloadPlugins)
        .await
        .expect("ReloadPlugins reply");
    state.apply_message(reload_reply.clone());
    match reload_reply {
        MessageBody::PluginsList(payload) => {
            let reloaded_douyin = payload
                .plugins
                .iter()
                .find(|p| p.id == "builtin.douyin")
                .expect("builtin.douyin after reload");
            assert_eq!(
                reloaded_douyin.settings["filename_template"],
                json!("{author}_{description}")
            );
            assert_eq!(reloaded_douyin.settings["strip_hashtags"], json!(true));
            assert_eq!(reloaded_douyin.settings["max_filename_length"], json!(140));

            let reloaded_user = payload
                .plugins
                .iter()
                .find(|p| p.id == "community.sensitive-demo")
                .expect("imported plugin after reload");
            assert_eq!(reloaded_user.status, PluginStatus::PendingApproval);
        }
        other => panic!("expected PluginsList on reload, got {other:?}"),
    }

    client.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
