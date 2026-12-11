mod common;

use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{Envelope, MediaPanelSettings, MessageBody};
use adm_platform::{BrowserKind, FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use common::{connect_ws, send_req, temp_test_dir};
use futures_util::StreamExt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn spawn_daemon_with_platform(
    download_dir: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager, Arc<FakeOsPlatform>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let platform = Arc::new(FakeOsPlatform::new());
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        download_dir,
        token.to_string(),
        addr.port(),
        store,
        platform.clone(),
    )
    .unwrap();
    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });
    (addr, mgr, platform)
}

#[tokio::test]
async fn opera_native_host_diagnostics_install_and_uninstall_e2e() {
    let dir = temp_test_dir("t10_opera");
    let token = "tok_t10_opera";
    let (addr, _mgr, platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    let init = send_req(&mut ws, 1, MessageBody::GetDiagnostics).await;
    let MessageBody::DiagnosticsReport { report } = init.body else {
        panic!("expected DiagnosticsReport");
    };
    let browsers: Vec<&str> = report
        .native_hosts
        .iter()
        .map(|h| h.browser.as_str())
        .collect();
    assert_eq!(browsers, vec!["chrome", "edge", "brave", "opera", "firefox"]);
    assert!(report.native_hosts.iter().all(|h| !h.installed));

    // Install Opera individually
    let inst_opera = send_req(
        &mut ws,
        2,
        MessageBody::InstallNativeHost {
            browser: "opera".into(),
            extension_id: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()),
        },
    )
    .await;
    let MessageBody::DiagnosticsReport { report: r_opera } = inst_opera.body else {
        panic!("expected DiagnosticsReport");
    };
    let opera_host = r_opera
        .native_hosts
        .iter()
        .find(|h| h.browser == "opera")
        .unwrap();
    assert!(opera_host.installed);
    assert_eq!(r_opera.native_hosts.iter().filter(|h| h.installed).count(), 1);

    // Install all 5 browsers
    let inst_all = send_req(
        &mut ws,
        3,
        MessageBody::InstallNativeHost {
            browser: "all".into(),
            extension_id: None,
        },
    )
    .await;
    let MessageBody::DiagnosticsReport { report: r_all } = inst_all.body else {
        panic!("expected DiagnosticsReport");
    };
    assert_eq!(r_all.native_hosts.len(), 5);
    assert!(r_all.native_hosts.iter().all(|h| h.installed));

    // Uninstall Opera only; other 4 stay installed
    let uninst = send_req(
        &mut ws,
        4,
        MessageBody::UninstallNativeHost {
            browser: "opera".into(),
        },
    )
    .await;
    let MessageBody::DiagnosticsReport { report: r_after } = uninst.body else {
        panic!("expected DiagnosticsReport");
    };
    assert!(!r_after
        .native_hosts
        .iter()
        .find(|h| h.browser == "opera")
        .unwrap()
        .installed);
    assert_eq!(r_after.native_hosts.iter().filter(|h| h.installed).count(), 4);

    // Unknown browser returns clear error mentioning opera
    let bad = send_req(
        &mut ws,
        5,
        MessageBody::InstallNativeHost {
            browser: "netscape".into(),
            extension_id: None,
        },
    )
    .await;
    let MessageBody::Error { message, .. } = bad.body else {
        panic!("expected Error for unsupported browser");
    };
    assert!(message.contains("opera"), "error should mention opera: {message}");

    let actions = platform.actions();
    assert!(actions.iter().any(|a| matches!(
        a,
        PlatformAction::InstallNativeHost {
            browser: BrowserKind::Opera,
            ..
        }
    )));
    assert!(actions.contains(&PlatformAction::UninstallNativeHost {
        browser: BrowserKind::Opera,
    }));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn welcome_and_config_updated_hot_push_dual_hotkeys_and_media_panel_settings() {
    let dir = temp_test_dir("t10_hotpush");
    let token = "tok_t10_hotpush";
    let (addr, _mgr, _platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    let mut ext_ws = connect_ws(addr, token).await;
    let mut gui_ws = connect_ws(addr, token).await;

    // 1. Opera extension Hello receives Welcome with default dual hotkeys and MediaPanelSettings.
    let hello = send_req(
        &mut ext_ws,
        1,
        MessageBody::Hello {
            client_version: "0.2.0".into(),
            browser: "opera".into(),
            auth_token: Some(token.into()),
        },
    )
    .await;
    let MessageBody::Welcome {
        force_capture_hotkey,
        bypass_capture_hotkey,
        media_panel,
        ..
    } = hello.body
    else {
        panic!("expected Welcome");
    };
    assert_eq!(force_capture_hotkey, "Alt+Shift");
    assert_eq!(bypass_capture_hotkey, "Alt");
    assert_eq!(media_panel, MediaPanelSettings::default());

    // 2. Updating dual hotkeys, URL path exclusions, and media_panel immediately pushes ConfigUpdated.
    let snap = send_req(&mut gui_ws, 2, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.force_capture_hotkey = "Insert".into();
    settings.bypass_capture_hotkey = "Delete".into();
    settings.excluded_domains = vec![
        "*.corp.local".into(),
        "https://cdn.example.com/private/*.bin".into(),
    ];
    settings.media_panel.min_size_kb = 1024;
    settings.media_panel.excluded_domains = vec!["ads.example.com".into()];
    settings.media_panel.capture_audio_players = false;
    settings.media_panel.custom_extensions = vec!["mp4".into(), "mp3".into(), "vtt".into()];

    let _ = send_req(&mut gui_ws, 3, MessageBody::UpdateSettings { settings }).await;

    let (pushed_force, pushed_bypass, pushed_excluded, pushed_panel) =
        timeout(Duration::from_secs(5), async {
            while let Some(Ok(Message::Text(txt))) = ext_ws.next().await {
                let env: Envelope = serde_json::from_str(&txt).unwrap();
                if let MessageBody::ConfigUpdated {
                    force_capture_hotkey,
                    bypass_capture_hotkey,
                    excluded_domains,
                    media_panel,
                    ..
                } = env.body
                {
                    return (
                        force_capture_hotkey,
                        bypass_capture_hotkey,
                        excluded_domains,
                        media_panel,
                    );
                }
            }
            panic!("WS closed before ConfigUpdated");
        })
        .await
        .expect("timed out waiting for ConfigUpdated");

    assert_eq!(pushed_force, "Insert");
    assert_eq!(pushed_bypass, "Delete");
    assert_eq!(
        pushed_excluded,
        vec![
            "*.corp.local".to_string(),
            "https://cdn.example.com/private/*.bin".to_string(),
        ]
    );
    assert_eq!(pushed_panel.min_size_kb, 1024);
    assert_eq!(pushed_panel.excluded_domains, vec!["ads.example.com".to_string()]);
    assert!(!pushed_panel.capture_audio_players);
    assert_eq!(
        pushed_panel.custom_extensions,
        vec!["mp4".to_string(), "mp3".to_string(), "vtt".to_string()]
    );

    // 3. Backwards compatibility: legacy Welcome / ConfigUpdated JSON without new fields deserializes cleanly.
    let legacy_welcome: MessageBody = serde_json::from_str(
        r#"{
            "type": "welcome",
            "protocol_version": 1,
            "daemon_version": "0.1.0",
            "ws_url": "ws://127.0.0.1:17890",
            "auth_token": "tok",
            "capture_extensions": ["zip"],
            "excluded_domains": []
        }"#,
    )
    .expect("legacy Welcome JSON must deserialize with defaults");
    let MessageBody::Welcome {
        bypass_capture_hotkey: legacy_bypass,
        media_panel: legacy_panel,
        ..
    } = legacy_welcome
    else {
        panic!("expected Welcome");
    };
    assert_eq!(legacy_bypass, "Alt");
    assert_eq!(legacy_panel, MediaPanelSettings::default());

    let legacy_cfg: MessageBody = serde_json::from_str(
        r#"{
            "type": "config_updated",
            "capture_extensions": ["zip"],
            "excluded_domains": []
        }"#,
    )
    .expect("legacy ConfigUpdated JSON must deserialize with defaults");
    let MessageBody::ConfigUpdated {
        bypass_capture_hotkey: legacy_cfg_bypass,
        media_panel: legacy_cfg_panel,
        ..
    } = legacy_cfg
    else {
        panic!("expected ConfigUpdated");
    };
    assert_eq!(legacy_cfg_bypass, "Alt");
    assert_eq!(legacy_cfg_panel, MediaPanelSettings::default());

    let _ = std::fs::remove_dir_all(&dir);
}
