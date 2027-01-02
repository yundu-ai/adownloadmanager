use super::*;

#[test]
fn redacts_all_passwords_including_per_protocol_proxies_in_debug_and_broadcast_copy() {
    let mut settings = AppSettings::default();
    settings.proxy_password = "super-secret-proxy-pw".into();
    settings.site_logins.push(SiteLogin {
        pattern: "*.example.com".into(),
        path_prefix: "/protected".into(),
        protocol: "all".into(),
        username: "alice".into(),
        password: "super-secret-site-pw".into(),
        domain: None,
    });
    settings.per_protocol_proxies = PerProtocolProxies {
        http: Some(ManualProxySpec {
            scheme: "http".into(),
            host: "127.0.0.1".into(),
            port: "8080".into(),
            username: "u1".into(),
            password: "secret-http-proxy-pw".into(),
        }),
        https: Some(ManualProxySpec {
            scheme: "https".into(),
            host: "127.0.0.1".into(),
            port: "8443".into(),
            username: "u2".into(),
            password: "secret-https-proxy-pw".into(),
        }),
        ftp: Some(ManualProxySpec {
            scheme: "http".into(),
            host: "127.0.0.1".into(),
            port: "2121".into(),
            username: "u3".into(),
            password: "secret-ftp-proxy-pw".into(),
        }),
        socks5: Some(ManualProxySpec {
            scheme: "socks5h".into(),
            host: "127.0.0.1".into(),
            port: "1080".into(),
            username: "u4".into(),
            password: "secret-socks-proxy-pw".into(),
        }),
    };

    let dbg = format!("{settings:?}");
    for secret in [
        "super-secret-proxy-pw",
        "super-secret-site-pw",
        "secret-http-proxy-pw",
        "secret-https-proxy-pw",
        "secret-ftp-proxy-pw",
        "secret-socks-proxy-pw",
    ] {
        assert!(!dbg.contains(secret), "Debug output leaked secret: {secret}");
    }
    assert!(dbg.contains("[REDACTED]"));

    let safe = settings.redacted();
    assert_eq!(safe.proxy_password, REDACTED_SECRET);
    assert_eq!(safe.site_logins[0].password, REDACTED_SECRET);
    assert_eq!(
        safe.per_protocol_proxies.http.as_ref().unwrap().password,
        REDACTED_SECRET
    );
    assert_eq!(
        safe.per_protocol_proxies.https.as_ref().unwrap().password,
        REDACTED_SECRET
    );
    assert_eq!(
        safe.per_protocol_proxies.ftp.as_ref().unwrap().password,
        REDACTED_SECRET
    );
    assert_eq!(
        safe.per_protocol_proxies.socks5.as_ref().unwrap().password,
        REDACTED_SECRET
    );
    assert_eq!(settings.proxy_password, "super-secret-proxy-pw");
}

#[test]
fn deserializes_legacy_settings_json_with_v2_defaults() {
    let legacy = r#"{"language":"en","default_max_connections":12}"#;
    let parsed: AppSettings = serde_json::from_str(legacy).unwrap();
    assert_eq!(parsed.language, "en");
    assert_eq!(parsed.default_max_connections, 12);
    assert_eq!(parsed.duplicate_url_policy, DuplicateUrlPolicy::Ask);
    assert_eq!(parsed.temp_download_dir, "");
    assert!(!parsed.ignore_server_mtime_on_resume);
    assert!(!parsed.set_file_mtime_from_server);
    assert!(!parsed.remember_last_category_dir);
    assert!(!parsed.offer_prefetch_enabled);
    assert_eq!(parsed.offer_prefetch_max_mb, 32);
    assert_eq!(parsed.bypass_capture_hotkey, "Alt");
    assert!(!parsed.download_quota.enabled);
    assert_eq!(parsed.live_recording_max_hours, 6);
    assert_eq!(parsed.live_recording_max_gb, 20);
    assert_eq!(parsed.ui_preferences.theme, "system");
    assert_eq!(parsed.ui_preferences.preset, "modern");
    assert!(parsed.quick_update_enabled);
    assert_eq!(parsed.quick_update_interval_days, 7);
    assert!(parsed.sound_events.task_complete.enabled);
    assert!(parsed.media_panel.capture_audio_players);
    assert!(parsed.media_panel.show_selection_bubble);
    assert!(parsed.download_dir_history.is_empty());
}

#[test]
fn download_dir_history_keeps_newest_first_and_is_bounded() {
    let mut history = Vec::new();
    for i in 0..DOWNLOAD_DIR_HISTORY_LIMIT + 3 {
        remember_download_dir(&mut history, &format!("D:\\Downloads\\dir-{i}"));
    }
    assert_eq!(history.len(), DOWNLOAD_DIR_HISTORY_LIMIT);
    let newest = format!("D:\\Downloads\\dir-{}", DOWNLOAD_DIR_HISTORY_LIMIT + 2);
    assert_eq!(history.first().map(String::as_str), Some(newest.as_str()));

    let existing = history[4].clone();
    remember_download_dir(&mut history, &format!("{existing}\\\\"));
    assert_eq!(history.first(), Some(&existing));
    assert_eq!(history.iter().filter(|dir| **dir == existing).count(), 1);
    assert_eq!(history.len(), DOWNLOAD_DIR_HISTORY_LIMIT);
    remember_download_dir(&mut history, "   ");
    assert_eq!(history.len(), DOWNLOAD_DIR_HISTORY_LIMIT);
}

#[test]
fn download_dir_history_survives_settings_roundtrip() {
    let mut settings = AppSettings::default();
    remember_download_dir(&mut settings.download_dir_history, "D:\\Downloads\\A");
    remember_download_dir(&mut settings.download_dir_history, "E:\\Media");
    let json = serde_json::to_string(&settings).unwrap();
    let parsed: AppSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(
        parsed.download_dir_history,
        vec!["E:\\Media".to_string(), "D:\\Downloads\\A".to_string()]
    );
}
