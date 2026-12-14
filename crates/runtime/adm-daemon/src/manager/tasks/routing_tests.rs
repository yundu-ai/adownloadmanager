use crate::manager::DownloadManager;
use adm_ipc::{Envelope, ManualProxySpec, MessageBody, PerProtocolProxies};
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use std::path::PathBuf;
use std::sync::Arc;

fn make_test_manager(tag: &str) -> (DownloadManager, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "adm_routing_test_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.clone(),
        "test-token".into(),
        0,
        store,
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();
    (mgr, dir)
}

#[tokio::test]
async fn test_proxy_route_evaluates_manual_per_protocol_bypass_and_pac() {
    let (mgr, dir) = make_test_manager("all_modes");

    // 1. Direct mode
    let mut cfg = mgr.settings().await;
    cfg.proxy_mode = "direct".into();
    mgr.apply_settings(cfg.clone()).await.unwrap();
    let res = mgr
        .handle_envelope(Envelope::request(
            1,
            MessageBody::TestProxyRoute {
                url: "https://example.com/archive.zip".into(),
            },
        ))
        .await;
    match res.body {
        MessageBody::ProxyRouteTestResult {
            resolved_route,
            bypassed,
            error,
            ..
        } => {
            assert_eq!(resolved_route, "DIRECT");
            assert!(!bypassed);
            assert!(error.is_none());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    // 2. Manual global proxy with password redaction & bypass rule
    cfg.proxy_mode = "manual".into();
    cfg.proxy_scheme = "http".into();
    cfg.proxy_host = "10.0.0.2".into();
    cfg.proxy_port = "8080".into();
    cfg.proxy_username = "alice".into();
    cfg.proxy_password = "super-secret-password".into();
    cfg.proxy_bypass_list = vec!["*.internal.corp".into()];
    mgr.apply_settings(cfg.clone()).await.unwrap();

    let manual_res = mgr
        .handle_test_proxy_route("https://downloads.example.org/file.bin".into())
        .await;
    match manual_res {
        MessageBody::ProxyRouteTestResult {
            resolved_route,
            bypassed,
            error,
            ..
        } => {
            assert!(resolved_route.contains("10.0.0.2:8080"), "{resolved_route}");
            assert!(
                !resolved_route.contains("super-secret-password"),
                "proxy password must be redacted: {resolved_route}"
            );
            assert!(!bypassed);
            assert!(error.is_none());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    let bypassed_res = mgr
        .handle_test_proxy_route("https://cdn.internal.corp/build.tar.gz".into())
        .await;
    match bypassed_res {
        MessageBody::ProxyRouteTestResult {
            resolved_route,
            bypassed,
            error,
            ..
        } => {
            assert_eq!(resolved_route, "DIRECT");
            assert!(bypassed);
            assert!(error.is_none());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    // 3. Per-protocol proxies route HTTP, HTTPS, and FTP independently
    cfg.per_protocol_proxies = PerProtocolProxies {
        http: Some(ManualProxySpec {
            scheme: "http".into(),
            host: "10.0.1.1".into(),
            port: "3128".into(),
            ..Default::default()
        }),
        https: Some(ManualProxySpec {
            scheme: "http".into(),
            host: "10.0.1.2".into(),
            port: "8443".into(),
            ..Default::default()
        }),
        ftp: Some(ManualProxySpec {
            scheme: "socks5h".into(),
            host: "10.0.1.3".into(),
            port: "1080".into(),
            ..Default::default()
        }),
        socks5: None,
    };
    mgr.apply_settings(cfg.clone()).await.unwrap();

    let http_res = mgr
        .handle_test_proxy_route("http://mirror.example.com/a.iso".into())
        .await;
    let https_res = mgr
        .handle_test_proxy_route("https://mirror.example.com/a.iso".into())
        .await;
    let ftp_res = mgr
        .handle_test_proxy_route("ftp://mirror.example.com/a.iso".into())
        .await;

    assert!(matches!(http_res, MessageBody::ProxyRouteTestResult { ref resolved_route, .. } if resolved_route == "http://10.0.1.1:3128"));
    assert!(matches!(https_res, MessageBody::ProxyRouteTestResult { ref resolved_route, .. } if resolved_route == "http://10.0.1.2:8443"));
    assert!(matches!(ftp_res, MessageBody::ProxyRouteTestResult { ref resolved_route, .. } if resolved_route == "socks5h://10.0.1.3:1080"));

    // 4. Real JS PAC script with multi-directive failover chain
    let pac_path = dir.join("rules.pac");
    std::fs::write(
        &pac_path,
        r#"
function FindProxyForURL(url, host) {
    if (shExpMatch(host, "*.video.example")) {
        return "SOCKS5 127.0.0.1:10808; PROXY 127.0.0.1:7897; DIRECT";
    }
    return "DIRECT";
}
"#,
    )
    .unwrap();
    cfg.proxy_mode = "pac".into();
    cfg.proxy_pac_url = pac_path.display().to_string();
    mgr.apply_settings(cfg).await.unwrap();

    let pac_match = mgr
        .handle_test_proxy_route("https://edge.video.example/stream.mp4".into())
        .await;
    match pac_match {
        MessageBody::ProxyRouteTestResult {
            resolved_route,
            bypassed,
            error,
            ..
        } => {
            assert_eq!(
                resolved_route,
                "socks5h://127.0.0.1:10808 -> http://127.0.0.1:7897 -> DIRECT"
            );
            assert!(!bypassed);
            assert!(error.is_none());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    let pac_direct = mgr
        .handle_test_proxy_route("https://plain.example.org/file.txt".into())
        .await;
    assert!(matches!(
        pac_direct,
        MessageBody::ProxyRouteTestResult { ref resolved_route, bypassed: false, error: None, .. }
            if resolved_route == "DIRECT"
    ));

    // 5. Invalid URL reports clear error
    let bad = mgr.handle_test_proxy_route("not a valid url".into()).await;
    assert!(matches!(
        bad,
        MessageBody::ProxyRouteTestResult { error: Some(_), .. }
    ));

    let _ = std::fs::remove_dir_all(&dir);
}
