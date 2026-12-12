use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_desktop::ipc_client::{AdmWsClient, WsClientConfig, WsEvent};
use adm_desktop::state::DesktopState;
use adm_ipc::{
    ManualProxySpec, MessageBody, PerProtocolProxies, SiteLogin, SiteRule, SoundEventConfig,
    REDACTED_SECRET,
};
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_settings_e2e_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn ws_e2e_roundtrips_settings_redacted_secrets_site_rules_and_pac_route_tester() {
    let dir = temp_test_dir("settings_pac");
    let token = "desktop-settings-e2e-token-abcdef012345";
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
    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });

    let (client, mut event_rx) = AdmWsClient::start(WsClientConfig::with_token(addr.port(), token));
    let mut state = DesktopState::default();

    // 1. Hydrate initial snapshots including SiteRulesList & DiagnosticsReport
    let mut saw_settings = false;
    let mut saw_rules = false;
    let mut saw_diag = false;
    timeout(Duration::from_secs(5), async {
        while !(saw_settings && saw_rules && saw_diag) {
            let ev = event_rx.recv().await.expect("WS event stream open");
            if let WsEvent::Message(msg) = ev {
                match &msg {
                    MessageBody::SettingsSnapshot { .. } => saw_settings = true,
                    MessageBody::SiteRulesList { .. } => saw_rules = true,
                    MessageBody::DiagnosticsReport { .. } => saw_diag = true,
                    _ => {}
                }
                state.apply_message(msg);
            }
        }
    })
    .await
    .expect("initial hydration including SiteRulesList should complete");

    assert!(state
        .diagnostics
        .as_ref()
        .unwrap()
        .native_hosts
        .iter()
        .any(|h| h.browser == "opera"));

    // 2. UpdateSettings roundtrip: per-protocol proxies, redacted secrets, sounds, timestamps, site logins
    let mut next = state.settings.clone();
    next.language = "en".into();
    next.temp_download_dir = dir.join("temp_dl").display().to_string();
    next.ignore_server_mtime_on_resume = true;
    next.set_file_mtime_from_server = true;
    next.remember_last_category_dir = true;
    next.offer_prefetch_enabled = true;
    next.offer_prefetch_max_mb = 64;
    next.sound_events.task_complete = SoundEventConfig {
        enabled: true,
        sound_path: "builtin:glass".into(),
    };
    next.proxy_mode = "manual".into();
    next.proxy_password = "real-global-secret".into();
    next.proxy_bypass_list = vec!["*.local.corp".into()];
    next.per_protocol_proxies = PerProtocolProxies {
        http: Some(ManualProxySpec {
            scheme: "http".into(),
            host: "10.20.0.1".into(),
            port: "8080".into(),
            username: "u".into(),
            password: "real-http-secret".into(),
        }),
        https: Some(ManualProxySpec {
            scheme: "http".into(),
            host: "10.20.0.2".into(),
            port: "8443".into(),
            ..Default::default()
        }),
        ftp: None,
        socks5: None,
    };
    next.site_logins = vec![SiteLogin {
        pattern: "builds.example.org".into(),
        path_prefix: "/private/builds".into(),
        protocol: "http".into(),
        username: "ci".into(),
        password: "real-login-secret".into(),
        domain: Some("CORP".into()),
    }];

    let updated = client
        .request(MessageBody::UpdateSettings {
            settings: next.clone(),
        })
        .await
        .expect("UpdateSettings reply");
    let MessageBody::SettingsUpdated { settings: saved, .. } = updated else {
        panic!("expected SettingsUpdated, got {updated:?}");
    };
    // Broadcast/reply settings must redact all passwords (ADR-0005)
    assert_eq!(saved.proxy_password, REDACTED_SECRET);
    assert_eq!(
        saved.per_protocol_proxies.http.as_ref().unwrap().password,
        REDACTED_SECRET
    );
    assert_eq!(saved.site_logins[0].password, REDACTED_SECRET);
    assert_eq!(saved.site_logins[0].path_prefix, "/private/builds");
    assert!(saved.ignore_server_mtime_on_resume);
    assert!(saved.set_file_mtime_from_server);

    // Sending back the redacted settings preserves real passwords in daemon storage
    let mut second = saved.clone();
    second.quick_update_interval_days = 14;
    let _ = client
        .request(MessageBody::UpdateSettings { settings: second })
        .await
        .expect("second UpdateSettings reply");
    let raw_daemon_settings = mgr.settings().await;
    assert_eq!(raw_daemon_settings.proxy_password, "real-global-secret");
    assert_eq!(
        raw_daemon_settings
            .per_protocol_proxies
            .http
            .as_ref()
            .unwrap()
            .password,
        "real-http-secret"
    );
    assert_eq!(raw_daemon_settings.site_logins[0].password, "real-login-secret");
    assert_eq!(raw_daemon_settings.quick_update_interval_days, 14);

    // 3. TestProxyRoute over live WebSocket: per-protocol, bypass, and real JS PAC script
    let route_http = client
        .request(MessageBody::TestProxyRoute {
            url: "http://mirror.example.org/file.bin".into(),
        })
        .await
        .expect("TestProxyRoute HTTP");
    match route_http {
        MessageBody::ProxyRouteTestResult {
            resolved_route,
            bypassed,
            error,
            ..
        } => {
            assert!(resolved_route.contains("10.20.0.1:8080"), "{resolved_route}");
            assert!(!resolved_route.contains("real-http-secret"));
            assert!(!bypassed);
            assert!(error.is_none());
        }
        other => panic!("unexpected route_http: {other:?}"),
    }

    let route_bypass = client
        .request(MessageBody::TestProxyRoute {
            url: "https://artifactory.local.corp/app.zip".into(),
        })
        .await
        .expect("TestProxyRoute bypass");
    assert!(matches!(
        route_bypass,
        MessageBody::ProxyRouteTestResult {
            ref resolved_route,
            bypassed: true,
            error: None,
            ..
        } if resolved_route == "DIRECT"
    ));

    let pac_file = dir.join("e2e.pac");
    std::fs::write(
        &pac_file,
        r#"function FindProxyForURL(url, host) {
            if (dnsDomainIs(host, ".cdn.test")) return "PROXY 127.0.0.1:7897; DIRECT";
            return "DIRECT";
        }"#,
    )
    .unwrap();
    let mut pac_cfg = saved.clone();
    pac_cfg.proxy_mode = "pac".into();
    pac_cfg.proxy_pac_url = pac_file.display().to_string();
    let _ = client
        .request(MessageBody::UpdateSettings { settings: pac_cfg })
        .await
        .expect("PAC UpdateSettings");

    let route_pac = client
        .request(MessageBody::TestProxyRoute {
            url: "https://edge.cdn.test/video.mp4".into(),
        })
        .await
        .expect("TestProxyRoute PAC");
    assert!(matches!(
        route_pac,
        MessageBody::ProxyRouteTestResult {
            ref resolved_route,
            bypassed: false,
            error: None,
            ..
        } if resolved_route == "http://127.0.0.1:7897 -> DIRECT"
    ));

    // 4. ListSiteRules & ImportSiteRulesJson hot-push roundtrip over real WebSocket
    let imported_rules = vec![SiteRule {
        id: "e2e-rule-1".into(),
        name: "E2E Video Rule".into(),
        host_patterns: vec!["*.media.test".into()],
        title_selector: Some("h1".into()),
        response_url_patterns: vec!["*.m3u8".into()],
        media_json_paths: vec![],
        media_regexes: vec![],
        subtitle_url_patterns: vec![],
        subtitle_json_paths: vec![],
        subtitle_regexes: vec![],
        subtitle_protocol: adm_ipc::SubtitleProtocolKind::Generic,
        enabled: true,
    }];
    let json = serde_json::to_string_pretty(&imported_rules).unwrap();
    let import_reply = client
        .request(MessageBody::ImportSiteRulesJson { json })
        .await
        .expect("ImportSiteRulesJson reply");
    let MessageBody::SiteRulesList { version, rules } = import_reply else {
        panic!("expected SiteRulesList, got {import_reply:?}");
    };
    assert!(version >= 2);
    assert_eq!(rules, imported_rules);

    let list_reply = client
        .request(MessageBody::ListSiteRules)
        .await
        .expect("ListSiteRules reply");
    assert!(matches!(
        list_reply,
        MessageBody::SiteRulesList { ref rules, .. } if rules == &imported_rules
    ));

    client.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
