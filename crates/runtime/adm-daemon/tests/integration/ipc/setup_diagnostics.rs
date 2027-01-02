use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::MessageBody;
use adm_platform::{BrowserKind, FakeOsPlatform, FfmpegInfo, PlatformAction};
use adm_store::TaskStore;
use crate::common::{connect_ws, send_req, temp_test_dir};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;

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
async fn diagnostics_native_host_install_uninstall_autostart_and_ffmpeg_status() {
    let dir = temp_test_dir("t11_diag");
    let token = "tok_t11_diag";
    let (addr, _mgr, platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    // 1. Initial diagnostics: daemon + WS ok, no hosts installed, autostart off, FFmpeg missing with capability note.
    let init = send_req(&mut ws, 1, MessageBody::GetDiagnostics).await;
    let MessageBody::DiagnosticsReport { report } = init.body else {
        panic!("expected DiagnosticsReport");
    };
    assert!(report.daemon_ok);
    assert!(report.ws_ok);
    assert!(!report.autostart_enabled);
    assert!(!report.ffmpeg_available);
    assert!(report.ffmpeg_capability_note.contains("pure-Rust"));
    assert_eq!(report.native_hosts.len(), 5);
    assert!(report.native_hosts.iter().all(|h| !h.installed));

    // 2. One-click install all 5 browsers (Chrome, Edge, Brave, Opera, Firefox).
    let inst_all = send_req(
        &mut ws,
        2,
        MessageBody::InstallNativeHost {
            browser: "all".into(),
            extension_id: Some("abcdefghijklmnopabcdefghijklmnop".into()),
        },
    )
    .await;
    let MessageBody::DiagnosticsReport { report: after_all } = inst_all.body else {
        panic!("expected DiagnosticsReport after install all");
    };
    assert!(after_all.native_hosts.iter().all(|h| h.installed));

    // 3. Uninstall Firefox only; other 4 remain installed.
    let uninst_ff = send_req(
        &mut ws,
        3,
        MessageBody::UninstallNativeHost {
            browser: "firefox".into(),
        },
    )
    .await;
    let MessageBody::DiagnosticsReport { report: after_ff } = uninst_ff.body else {
        panic!("expected DiagnosticsReport after uninstall");
    };
    let ff = after_ff
        .native_hosts
        .iter()
        .find(|h| h.browser == "firefox")
        .unwrap();
    assert!(!ff.installed);
    assert_eq!(after_ff.native_hosts.iter().filter(|h| h.installed).count(), 4);

    // 4. Enable then disable autostart and verify OsPlatform Fake actions.
    let auto_on = send_req(&mut ws, 4, MessageBody::SetAutostart { enabled: true }).await;
    let MessageBody::DiagnosticsReport { report: r_on } = auto_on.body else {
        panic!("expected DiagnosticsReport");
    };
    assert!(r_on.autostart_enabled);

    let auto_off = send_req(&mut ws, 5, MessageBody::SetAutostart { enabled: false }).await;
    let MessageBody::DiagnosticsReport { report: r_off } = auto_off.body else {
        panic!("expected DiagnosticsReport");
    };
    assert!(!r_off.autostart_enabled);

    // 5. Detect FFmpeg when available on platform.
    platform.set_ffmpeg(Some(FfmpegInfo {
        path: PathBuf::from("/usr/local/bin/ffmpeg"),
        version: "ffmpeg version 7.1".into(),
    }));
    let diag_ff = send_req(&mut ws, 6, MessageBody::GetDiagnostics).await;
    let MessageBody::DiagnosticsReport { report: r_ff } = diag_ff.body else {
        panic!("expected DiagnosticsReport");
    };
    assert!(r_ff.ffmpeg_available);
    assert_eq!(r_ff.ffmpeg_version.as_deref(), Some("ffmpeg version 7.1"));

    let actions = platform.actions();
    assert!(actions.iter().any(|a| matches!(
        a,
        PlatformAction::InstallNativeHost {
            browser: BrowserKind::Chrome,
            ..
        }
    )));
    assert!(actions.contains(&PlatformAction::UninstallNativeHost {
        browser: BrowserKind::Firefox
    }));
    assert!(actions
        .iter()
        .any(|a| matches!(a, PlatformAction::SetAutostart { enabled: true, .. })));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn native_host_install_requires_extension_id_for_chromium_browsers() {
    let dir = temp_test_dir("t11_diag_requires_ext_id");
    let token = "tok_t11_diag_requires_ext_id";
    let (addr, _mgr, platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    // Chromium browsers get a manifest bound to an extension ID; refuse to write the placeholder ID.
    let missing = send_req(
        &mut ws,
        1,
        MessageBody::InstallNativeHost {
            browser: "all".into(),
            extension_id: None,
        },
    )
    .await;
    let MessageBody::Error { code, message } = missing.body else {
        panic!("expected Error when Chromium install has no extension ID");
    };
    assert_eq!(code, "install_native_host_failed");
    assert!(message.contains("Chromium extension ID is required"), "{message}");
    assert!(platform.actions().is_empty());

    let diag = send_req(&mut ws, 2, MessageBody::GetDiagnostics).await;
    let MessageBody::DiagnosticsReport { report } = diag.body else {
        panic!("expected DiagnosticsReport");
    };
    assert!(report.native_hosts.iter().all(|h| !h.installed));

    // Firefox does not need a Chromium extension ID and still installs without one.
    let firefox = send_req(
        &mut ws,
        3,
        MessageBody::InstallNativeHost {
            browser: "firefox".into(),
            extension_id: None,
        },
    )
    .await;
    let MessageBody::DiagnosticsReport { report } = firefox.body else {
        panic!("expected Firefox install to succeed without a Chromium extension ID");
    };
    let firefox = report.native_hosts.iter().find(|h| h.browser == "firefox").unwrap();
    assert!(firefox.installed);
    assert!(platform.actions().iter().any(|a| matches!(
        a,
        PlatformAction::InstallNativeHost { browser: BrowserKind::Firefox, .. }
    )));

    let _ = std::fs::remove_dir_all(&dir);
}
