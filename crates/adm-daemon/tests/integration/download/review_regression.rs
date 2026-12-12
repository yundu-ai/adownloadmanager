use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{
    DuplicateUrlAction, DuplicateUrlPolicy, GrabberProjectConfigDto, GrabberTemplateDto,
    MessageBody, RemuxBackendPreference,
};
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use crate::common::{
    connect_ws, list_tasks, make_fmp4_init, make_fmp4_seg, make_payload, send_req,
    spawn_mock_range_server, spawn_test_daemon, temp_test_dir, wait_for_tasks_completed,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, Duration};

async fn spawn_daemon_with_platform(
    download_dir: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager, TaskStore, Arc<FakeOsPlatform>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let platform = Arc::new(FakeOsPlatform::new());
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        download_dir,
        token.to_string(),
        addr.port(),
        store.clone(),
        platform.clone(),
    )
    .unwrap();
    let srv = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, srv).await;
    });
    (addr, mgr, store, platform)
}

fn dl_file(url: String, filename: &str, method: Option<&str>) -> MessageBody {
    MessageBody::DownloadFile {
        url,
        filename: Some(filename.into()),
        headers: HashMap::new(),
        max_connections: Some(1),
        speed_limit_bps: None,
        conflict_policy: None,
        method: method.map(str::to_string),
        post_body_b64: None,
        expected_checksum: None,
        proxy_override: None,
        save_dir: None,
        queue_id: None,
        start_now: Some(true),
        completion_action: None,
    }
}

fn dl_media(manifest_url: String, filename: &str) -> MessageBody {
    MessageBody::DownloadMedia {
        manifest_url,
        filename: Some(filename.into()),
        headers: HashMap::new(),
        remux_backend: RemuxBackendPreference::Native,
        selection: None,
        proxy_override: None,
        save_dir: None,
        queue_id: None,
        start_now: Some(true),
        completion_action: None,
    }
}

#[tokio::test]
async fn grabber_templates_strip_cookie_secrets_and_unexpected_messages_never_leak_tokens() {
    let dir = temp_test_dir("rev_redaction");
    let token = "tok_rev_redaction";
    let (addr, _mgr, store) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    let mut cfg = GrabberProjectConfigDto::default();
    cfg.cookie_header = Some("session=TOP_SECRET_COOKIE_123".into());
    cfg.include_extensions = vec!["png".into()];
    let MessageBody::GrabberTemplatesList { templates } = send_req(
        &mut ws,
        1,
        MessageBody::SaveGrabberTemplate {
            template: GrabberTemplateDto {
                template_id: "tpl-secret-check".into(),
                name: "Secret Check".into(),
                is_builtin: false,
                config_json: serde_json::to_string(&cfg).unwrap(),
                updated_at: 0,
            },
        },
    )
    .await
    .body
    else {
        panic!("expected GrabberTemplatesList");
    };
    let saved = templates
        .iter()
        .find(|t| t.template_id == "tpl-secret-check")
        .unwrap();
    assert!(!saved.config_json.contains("TOP_SECRET_COOKIE_123"));
    let parsed: GrabberProjectConfigDto = serde_json::from_str(&saved.config_json).unwrap();
    assert!(parsed.cookie_header.is_none());

    // Legacy template with cookie_header injected directly into SQLite is sanitized on list.
    store
        .upsert_grabber_template(&GrabberTemplateDto {
            template_id: "tpl-legacy-cookie".into(),
            name: "Legacy".into(),
            is_builtin: false,
            config_json: serde_json::to_string(&cfg).unwrap(),
            updated_at: 1,
        })
        .unwrap();
    let MessageBody::GrabberTemplatesList { templates } =
        send_req(&mut ws, 2, MessageBody::ListGrabberTemplates).await.body
    else {
        panic!("expected GrabberTemplatesList");
    };
    assert!(templates.iter().all(|t| !t.config_json.contains("TOP_SECRET_COOKIE_123")));

    // Unexpected client MessageBody containing secrets never echoes raw fields in Error.
    let unexpected = send_req(
        &mut ws,
        3,
        MessageBody::Welcome {
            protocol_version: 1,
            daemon_version: "0.1.0".into(),
            ws_url: "ws://127.0.0.1:17890".into(),
            auth_token: "SUPER_SECRET_BEARER_987654".into(),
            capture_extensions: vec![],
            excluded_domains: vec![],
            site_rules: vec![],
            capture_rules: vec![],
            media_auto_best_quality: false,
            force_capture_hotkey: String::new(),
            bypass_capture_hotkey: String::new(),
            media_panel: Default::default(),
            subtitle_preferences: Default::default(),
        },
    )
    .await;
    match unexpected.body {
        MessageBody::Error { code, message } => {
            assert_eq!(code, "unexpected_message");
            assert!(!message.contains("SUPER_SECRET_BEARER_987654"));
        }
        other => panic!("expected Error, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn os_notification_sound_is_gated_by_desktop_presence_and_sound_events_toggle() {
    let dir = temp_test_dir("rev_notify_sound");
    let token = "tok_rev_sound";
    let (addr, _mgr, _store, platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(77, 16 * 1024));
    let url1 = spawn_mock_range_server(payload.clone(), 0, 0).await;
    let url2 = spawn_mock_range_server(payload, 0, 0).await;

    // 1. Headless with sound_events.task_complete.enabled = false -> OS notification is silent.
    let mut ws_headless = connect_ws(addr, token).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } =
        send_req(&mut ws_headless, 1, MessageBody::GetSettings).await.body
    else {
        panic!("expected SettingsSnapshot");
    };
    settings.notifications_enabled = true;
    settings.notification_sound = true;
    settings.sound_events.task_complete.enabled = false;
    let _ = send_req(&mut ws_headless, 2, MessageBody::UpdateSettings { settings: settings.clone() }).await;

    let MessageBody::DownloadDecision { task_id: Some(t1), .. } =
        send_req(&mut ws_headless, 3, dl_file(url1, "silent_headless.zip", None)).await.body
    else {
        panic!("expected task_id");
    };
    wait_for_tasks_completed(&mut ws_headless, &[t1], Duration::from_secs(10)).await;
    sleep(Duration::from_millis(120)).await;
    assert!(platform
        .actions()
        .iter()
        .any(|a| matches!(a, PlatformAction::NotifyCompletion { sound: false, .. })));

    // 2. adm-desktop connected with task_complete.enabled = true -> OS notification passes sound=false (no double-chime).
    let mut ws_desktop = connect_ws(addr, token).await;
    let _ = send_req(
        &mut ws_desktop,
        1,
        MessageBody::Hello {
            client_version: "0.1.0".into(),
            browser: "adm-desktop".into(),
            auth_token: Some(token.into()),
        },
    )
    .await;
    settings.sound_events.task_complete.enabled = true;
    let _ = send_req(&mut ws_desktop, 2, MessageBody::UpdateSettings { settings }).await;

    let before_len = platform.actions().len();
    let MessageBody::DownloadDecision { task_id: Some(t2), .. } =
        send_req(&mut ws_desktop, 3, dl_file(url2, "desktop_no_double.zip", None)).await.body
    else {
        panic!("expected task_id");
    };
    wait_for_tasks_completed(&mut ws_desktop, &[t2], Duration::from_secs(10)).await;
    sleep(Duration::from_millis(120)).await;
    assert!(platform.actions()[before_len..]
        .iter()
        .any(|a| matches!(a, PlatformAction::NotifyCompletion { sound: false, .. })));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn complete_address_refresh_applies_post_method_and_post_body_b64() {
    let dir = temp_test_dir("rev_post_refresh");
    let token = "tok_rev_post";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let payload = Arc::new(make_payload(88, 12 * 1024));
    let recorded_post = Arc::new(Mutex::new(Option::<(String, String)>::None));
    let (rec_srv, data_srv) = (recorded_post.clone(), payload.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let srv_addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (data, rec) = (data_srv.clone(), rec_srv.clone());
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut parts = req.lines().next().unwrap_or("").split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("/");
                if path.starts_with("/expired") {
                    let _ = sock.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    let _ = sock.shutdown().await;
                    return;
                }
                let body = req.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                if method == "POST" && !body.is_empty() {
                    *rec.lock().unwrap() = Some((method.clone(), body.clone()));
                }
                if method == "POST" && body == "token=fresh_post_body" {
                    let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len());
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&data).await;
                } else {
                    let _ = sock.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    let mut ws = connect_ws(addr, token).await;
    let MessageBody::DownloadDecision { task_id: Some(tid), .. } = send_req(
        &mut ws,
        1,
        dl_file(format!("http://{srv_addr}/expired/report.bin"), "report.bin", Some("GET")),
    )
    .await
    .body
    else {
        panic!("expected task_id");
    };

    let mut seq = 2u64;
    for _ in 0..40 {
        let tasks = list_tasks(&mut ws, &mut seq).await;
        if tasks[0].status.starts_with("failed") {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }

    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::BeginAddressRefresh { task_id: tid.clone() }).await;

    seq += 1;
    let bad = send_req(
        &mut ws,
        seq,
        MessageBody::CompleteAddressRefresh {
            task_id: tid.clone(),
            new_url: format!("http://{srv_addr}/fresh/report.bin"),
            headers: HashMap::new(),
            referer: None,
            cookies: None,
            user_agent: None,
            method: Some("POST".into()),
            post_body_b64: Some("%%%not-base64%%%".into()),
        },
    )
    .await;
    assert!(matches!(bad.body, MessageBody::Error { .. }));

    let b64_body = adm_core::auth::crypto::base64_encode(b"token=fresh_post_body");
    seq += 1;
    let ok = send_req(
        &mut ws,
        seq,
        MessageBody::CompleteAddressRefresh {
            task_id: tid.clone(),
            new_url: format!("http://{srv_addr}/fresh/report.bin"),
            headers: HashMap::from([("Content-Type".into(), "application/x-www-form-urlencoded".into())]),
            referer: None,
            cookies: None,
            user_agent: None,
            method: Some("POST".into()),
            post_body_b64: Some(b64_body),
        },
    )
    .await;
    assert!(matches!(ok.body, MessageBody::DownloadDecision { accepted: true, .. }));

    wait_for_tasks_completed(&mut ws, &[tid], Duration::from_secs(10)).await;
    assert_eq!(recorded_post.lock().unwrap().clone(), Some(("POST".into(), "token=fresh_post_body".into())));
    assert_eq!(std::fs::read(dir.join("General").join("report.bin")).unwrap(), *payload);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn download_media_enforces_duplicate_url_policy_ask_and_skip() {
    let dir = temp_test_dir("rev_media_dup");
    let token = "tok_rev_media_dup";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let m3u8 = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:4\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:4.0,\nseg0.m4s\n#EXT-X-ENDLIST\n";
    let routes = Arc::new(HashMap::from([
        ("/stream/index.m3u8".to_string(), m3u8.as_bytes().to_vec()),
        ("/stream/init.mp4".to_string(), make_fmp4_init(1)),
        ("/stream/seg0.m4s".to_string(), make_fmp4_seg(1, 1, 0x41, 1024)),
    ]));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let srv_addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
                if let Some(body) = routes.get(path) {
                    let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(body).await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    let mut ws = connect_ws(addr, token).await;
    let manifest_url = format!("http://{srv_addr}/stream/index.m3u8");

    let MessageBody::DownloadDecision { accepted: true, task_id: Some(tid1), .. } =
        send_req(&mut ws, 1, dl_media(manifest_url.clone(), "clip.mp4")).await.body
    else {
        panic!("expected initial media accepted");
    };
    wait_for_tasks_completed(&mut ws, &[tid1], Duration::from_secs(10)).await;

    // Duplicate DownloadMedia under default Ask policy -> pending_confirmation + DownloadAsNew
    let MessageBody::DownloadDecision {
        accepted: false,
        pending_confirmation: true,
        offer_id: Some(pid),
        ..
    } = send_req(&mut ws, 2, dl_media(format!("{manifest_url}#frag"), "clip.mp4")).await.body
    else {
        panic!("expected duplicate media Ask confirmation");
    };
    let MessageBody::DuplicateUrlResolved { task_id: Some(tid2), .. } = send_req(
        &mut ws,
        3,
        MessageBody::ResolveDuplicateUrl {
            pending_id: pid,
            action: DuplicateUrlAction::DownloadAsNew,
        },
    )
    .await
    .body
    else {
        panic!("expected DuplicateUrlResolved with new task_id");
    };
    wait_for_tasks_completed(&mut ws, &[tid2], Duration::from_secs(10)).await;
    assert!(dir.join("Video").join("clip (1).mp4").exists());

    // Under Skip policy -> duplicate DownloadMedia is skipped automatically
    let MessageBody::SettingsSnapshot { mut settings, .. } =
        send_req(&mut ws, 4, MessageBody::GetSettings).await.body
    else {
        panic!("expected SettingsSnapshot");
    };
    settings.duplicate_url_policy = DuplicateUrlPolicy::Skip;
    let _ = send_req(&mut ws, 5, MessageBody::UpdateSettings { settings }).await;

    let skipped = send_req(&mut ws, 6, dl_media(manifest_url, "clip.mp4")).await;
    assert!(matches!(
        skipped.body,
        MessageBody::DownloadDecision {
            accepted: false,
            task_id: None,
            pending_confirmation: false,
            ..
        }
    ));
    let _ = std::fs::remove_dir_all(&dir);
}
