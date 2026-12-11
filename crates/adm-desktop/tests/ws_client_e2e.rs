use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_desktop::ipc_client::{AdmWsClient, WsClientConfig, WsEvent};
use adm_desktop::state::{ConnectionStatus, DesktopState};
use adm_ipc::MessageBody;
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_desktop_e2e_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

async fn spawn_isolated_daemon(download_dir: PathBuf, token: &str) -> (SocketAddr, DownloadManager) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        download_dir,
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
    (addr, mgr)
}

async fn spawn_mock_range_server(payload: Arc<Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let data = payload.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range: Option<(u64, u64)> = None;
                for line in req.lines() {
                    if let Some(rest) = line
                        .strip_prefix("range: bytes=")
                        .or_else(|| line.strip_prefix("Range: bytes="))
                    {
                        if let Some((s, e)) = rest.trim().split_once('-') {
                            let start = s.parse::<u64>().unwrap_or(0);
                            let end = if e.is_empty() {
                                data.len() as u64 - 1
                            } else {
                                e.parse::<u64>().unwrap_or(data.len() as u64 - 1)
                            };
                            range = Some((start, end.min(data.len() as u64 - 1)));
                        }
                    }
                }
                let total = data.len() as u64;
                let (start, end, status) = match range {
                    Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                    None => (0, total - 1, "HTTP/1.1 200 OK"),
                };
                let slice = &data[start as usize..=end as usize];
                let hdr = format!(
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"desktop-e2e-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(slice).await;
                let _ = sock.shutdown().await;
            });
        }
    });

    format!("http://{addr}/release.bin")
}

#[tokio::test]
async fn ws_client_authenticates_hydrates_submits_download_and_streams_live_progress() {
    let dir = temp_test_dir("ws_hydrate");
    let token = "desktop-e2e-token-0123456789abcdef";
    let payload: Vec<u8> = (0..(96 * 1024))
        .map(|i| ((i * 31 + 11) & 0xFF) as u8)
        .collect();
    let file_url = spawn_mock_range_server(Arc::new(payload.clone())).await;
    let (addr, _mgr) = spawn_isolated_daemon(dir.clone(), token).await;

    // 1. Wrong bearer token fails to reach Connected state
    let (bad_client, mut bad_rx) =
        AdmWsClient::start(WsClientConfig::with_token(addr.port(), "wrong-token"));
    let bad_err = timeout(Duration::from_secs(3), async {
        while let Some(ev) = bad_rx.recv().await {
            if let WsEvent::StatusChanged(ConnectionStatus::Error(_)) = ev {
                return true;
            }
        }
        false
    })
    .await
    .expect("bad token should emit error status");
    assert!(bad_err);
    bad_client.shutdown();

    // 2. Valid bearer token authenticates and hydrates all snapshots into DesktopState
    let (client, mut event_rx) = AdmWsClient::start(WsClientConfig::with_token(addr.port(), token));
    let mut state = DesktopState::default();

    let mut saw_tasks = false;
    let mut saw_queues = false;
    let mut saw_categories = false;
    let mut saw_settings = false;
    let mut saw_quota = false;
    let mut saw_templates = false;
    let mut saw_diagnostics = false;

    timeout(Duration::from_secs(5), async {
        while !(saw_tasks
            && saw_queues
            && saw_categories
            && saw_settings
            && saw_quota
            && saw_templates
            && saw_diagnostics)
        {
            let ev = event_rx.recv().await.expect("WS event stream open");
            match ev {
                WsEvent::StatusChanged(s) => state.set_connection_status(s),
                WsEvent::Message(msg) => {
                    match &msg {
                        MessageBody::TaskList { .. } => saw_tasks = true,
                        MessageBody::QueueList { .. } => saw_queues = true,
                        MessageBody::CategoryList { .. } => saw_categories = true,
                        MessageBody::SettingsSnapshot { .. } => saw_settings = true,
                        MessageBody::QuotaStatus { .. } => saw_quota = true,
                        MessageBody::GrabberTemplatesList { .. } => saw_templates = true,
                        MessageBody::DiagnosticsReport { .. } => saw_diagnostics = true,
                        _ => {}
                    }
                    state.apply_message(msg);
                }
            }
        }
    })
    .await
    .expect("initial snapshot hydration should complete promptly");

    assert_eq!(state.connection.status, ConnectionStatus::Connected);
    assert!(!state.connection.daemon_version.is_empty());
    assert!(!state.queues.is_empty());
    assert!(!state.categories.is_empty());
    assert!(state.quota.is_some());
    assert!(state.diagnostics.is_some());

    // 3. Correlated request(DownloadFile) returns DownloadDecision with task_id
    let mut direct_settings = state.settings.clone();
    direct_settings.proxy_mode = "direct".into();
    let updated = client
        .request(MessageBody::UpdateSettings {
            settings: direct_settings,
        })
        .await
        .expect("UpdateSettings reply");
    assert!(matches!(updated, MessageBody::SettingsUpdated { .. }));

    let decision = client
        .request(MessageBody::DownloadFile {
            url: file_url,
            filename: Some("desktop_e2e.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(4),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
            save_dir: None,
            queue_id: None,
            start_now: Some(true),
            completion_action: None,
        })
        .await
        .expect("DownloadFile reply");

    let MessageBody::DownloadDecision {
        accepted: true,
        task_id: Some(task_id),
        ..
    } = decision
    else {
        panic!("expected accepted DownloadDecision, got {decision:?}");
    };

    // 4. Consume live TaskProgress events into DesktopState until completed
    timeout(Duration::from_secs(10), async {
        loop {
            let ev = event_rx.recv().await.expect("WS event stream open");
            if let WsEvent::Message(msg) = ev {
                let outcome = state.apply_message(msg);
                if outcome.needs_task_list_refresh {
                    client.send(MessageBody::ListTasks);
                }
                if let Some(task) = state.tasks.get(&task_id) {
                    if task.status == "completed" {
                        break;
                    }
                }
            }
        }
    })
    .await
    .expect("task should complete via live TaskProgress");

    let finished = state.tasks.get(&task_id).expect("task present in state");
    assert_eq!(finished.filename, "desktop_e2e.bin");
    assert_eq!(finished.downloaded_bytes, payload.len() as u64);
    assert_eq!(std::fs::read(&finished.output_path).unwrap(), payload);

    // 5. Single-instance FocusGui handoff reaches active desktop client
    assert!(adm_desktop::bootstrap::send_focus_via_ws(addr.port(), Some(token)).await);
    let saw_focus = timeout(Duration::from_secs(3), async {
        while let Some(ev) = event_rx.recv().await {
            if let WsEvent::Message(msg) = ev {
                let outcome = state.apply_message(msg);
                if outcome.focus_window {
                    return true;
                }
            }
        }
        false
    })
    .await
    .expect("FocusGui broadcast should arrive");
    assert!(saw_focus);
    assert_eq!(state.ui.focus_requested_seq, 1);

    client.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn ws_client_reconnects_automatically_when_daemon_becomes_available() {
    let dir = temp_test_dir("ws_reconnect");
    let token = "desktop-reconnect-token-99887766";

    // Reserve a free port, drop listener, start client while daemon is still down.
    let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let (client, mut event_rx) = AdmWsClient::start(WsClientConfig::with_token(port, token));

    // Wait for first error status (daemon not yet listening)
    timeout(Duration::from_secs(3), async {
        while let Some(ev) = event_rx.recv().await {
            if matches!(ev, WsEvent::StatusChanged(ConnectionStatus::Error(_))) {
                return;
            }
        }
        panic!("stream closed");
    })
    .await
    .expect("should observe initial connection error");

    // Now start daemon on that exact port
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.clone(),
        token.to_string(),
        port,
        store,
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, mgr).await;
    });

    // Client should reconnect via exponential backoff and hydrate Welcome!
    let reconnected = timeout(Duration::from_secs(5), async {
        while let Some(ev) = event_rx.recv().await {
            if matches!(ev, WsEvent::Message(MessageBody::Welcome { .. })) {
                return true;
            }
        }
        false
    })
    .await
    .expect("client should reconnect and receive Welcome");
    assert!(reconnected);

    client.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
