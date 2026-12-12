use adm_daemon::{run_local_ipc_server_at, run_ws_server_on_listener, DownloadManager};
use adm_ipc::{read_frame_async, write_frame_async, Envelope, MessageBody};
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_ws_e2e_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

async fn spawn_test_daemon(download_dir: PathBuf, token: &str) -> (SocketAddr, DownloadManager) {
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
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"e2e-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(slice).await;
                let _ = sock.shutdown().await;
            });
        }
    });

    format!("http://{addr}/payload.bin")
}

#[tokio::test]
async fn rejects_untrusted_web_origin_and_missing_bearer_token() {
    let dir = temp_test_dir("auth");
    let token = "0123456789abcdef0123456789abcdef";
    let (addr, _mgr) = spawn_test_daemon(dir.clone(), token).await;

    // 1. No origin + no token -> rejected
    let no_token_url = format!("ws://{addr}");
    assert!(
        tokio_tungstenite::connect_async(&no_token_url).await.is_err(),
        "local client without bearer token must be rejected"
    );

    // 2. Spoofed chrome-extension Origin WITHOUT token -> rejected (ADR-0004)
    let mut spoof_ext_req = format!("ws://{addr}").into_client_request().unwrap();
    spoof_ext_req
        .headers_mut()
        .insert("Origin", "chrome-extension://spoofed".parse().unwrap());
    assert!(
        tokio_tungstenite::connect_async(spoof_ext_req)
            .await
            .is_err(),
        "extension origin without valid bearer token must be rejected"
    );

    // 3. Arbitrary web Origin (even with token) -> rejected to prevent CSRF
    let mut evil_req = format!("ws://{addr}/?token={token}")
        .into_client_request()
        .unwrap();
    evil_req
        .headers_mut()
        .insert("Origin", "https://evil.example".parse().unwrap());
    assert!(
        tokio_tungstenite::connect_async(evil_req).await.is_err(),
        "untrusted web origin must always be rejected"
    );

    // 4. No origin + valid token -> accepted
    let ok_url = format!("ws://{addr}/?token={token}");
    let (mut ws, _) = tokio_tungstenite::connect_async(&ok_url)
        .await
        .expect("authorized local client should connect");
    ws.send(Message::Text(
        serde_json::to_string(&Envelope::request(1, MessageBody::Ping))
            .unwrap()
            .into(),
    ))
    .await
    .unwrap();
    let msg = ws.next().await.unwrap().unwrap();
    let reply: Envelope = serde_json::from_str(msg.to_text().unwrap()).unwrap();
    assert!(matches!(reply.body, MessageBody::Pong));

    // 5. FocusGui broadcast reaches connected GUI client
    let (mut ws2, _) = tokio_tungstenite::connect_async(&ok_url)
        .await
        .expect("second authorized client should connect");
    ws2.send(Message::Text(
        serde_json::to_string(&Envelope::request(1, MessageBody::FocusGui))
            .unwrap()
            .into(),
    ))
    .await
    .unwrap();
    let focus_ev = timeout(Duration::from_secs(3), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if matches!(env.body, MessageBody::FocusGui) {
                return true;
            }
        }
        false
    })
    .await
    .unwrap();
    assert!(focus_ev, "FocusGui must broadcast to active GUI client");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn end_to_end_download_settings_and_lifecycle_over_websocket_ipc() {
    let dir = temp_test_dir("lifecycle");
    let token = "fedcba9876543210fedcba9876543210";
    let payload: Vec<u8> = (0..(128 * 1024))
        .map(|i| ((i * 19 + 7) & 0xFF) as u8)
        .collect();
    let file_url = spawn_mock_range_server(Arc::new(payload.clone())).await;
    let (addr, _mgr) = spawn_test_daemon(dir.clone(), token).await;

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/?token={token}"))
        .await
        .expect("connect WS client");

    async fn send_and_wait_reply(
        ws: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        seq: u64,
        body: MessageBody,
    ) -> Envelope {
        ws.send(Message::Text(
            serde_json::to_string(&Envelope::request(seq, body))
                .unwrap()
                .into(),
        ))
        .await
        .unwrap();
        timeout(Duration::from_secs(5), async {
            while let Some(Ok(Message::Text(txt))) = ws.next().await {
                let env: Envelope = serde_json::from_str(&txt).unwrap();
                if env.reply_to == Some(seq) {
                    return env;
                }
            }
            panic!("WS closed before reply to seq {seq}");
        })
        .await
        .expect("timed out waiting for WS reply")
    }

    // 1. Read & update settings purely over WebSocket
    let snap = send_and_wait_reply(&mut ws, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.language = "en".into();
    settings.default_max_connections = 4;
    settings.proxy_mode = "direct".into();

    let updated = send_and_wait_reply(
        &mut ws,
        2,
        MessageBody::UpdateSettings {
            settings: settings.clone(),
        },
    )
    .await;
    assert!(matches!(updated.body, MessageBody::SettingsUpdated { .. }));

    let snap2 = send_and_wait_reply(&mut ws, 3, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot {
        settings: persisted,
        ..
    } = snap2.body
    else {
        panic!("expected SettingsSnapshot");
    };
    assert_eq!(persisted.language, "en");
    assert_eq!(persisted.default_max_connections, 4);

    // 2. Start a DownloadFile over WebSocket and wait for completion event
    let dec = send_and_wait_reply(
        &mut ws,
        4,
        MessageBody::DownloadFile {
            url: file_url,
            filename: Some("e2e_file.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(4),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        accepted: true,
        task_id: Some(task_id),
        ..
    } = dec.body
    else {
        panic!("expected accepted DownloadDecision, got {:?}", dec.body);
    };

    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: ref tid,
                ref status,
                ..
            } = env.body
            {
                if tid == &task_id && status == "completed" {
                    return;
                }
            }
        }
        panic!("WS closed before download completed");
    })
    .await
    .expect("download should complete promptly");

    let out_file = dir.join("General").join("e2e_file.bin");
    assert_eq!(std::fs::read(&out_file).unwrap(), payload);

    // 3. ListTasks and DeleteTask(delete_file=true) over WebSocket
    let listed = send_and_wait_reply(&mut ws, 5, MessageBody::ListTasks).await;
    let MessageBody::TaskList { tasks } = listed.body else {
        panic!("expected TaskList");
    };
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].task_id, task_id);

    let del = send_and_wait_reply(
        &mut ws,
        6,
        MessageBody::DeleteTask {
            task_id,
            delete_file: true,
        },
    )
    .await;
    assert!(matches!(del.body, MessageBody::Ack { ok: true, .. }));
    assert!(!out_file.exists(), "delete_file=true should remove output file");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn local_ipc_socket_roundtrips_framed_envelopes() {
    let dir = temp_test_dir("local_ipc");
    let token = "11223344556677881122334455667788";
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.clone(),
        token.to_string(),
        17890,
        store,
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();

    #[cfg(windows)]
    let endpoint = format!(r"\\.\pipe\adm-test-{}", uuid::Uuid::new_v4());
    #[cfg(unix)]
    let endpoint = format!(
        "/tmp/adm_t_{}.sock",
        &uuid::Uuid::new_v4().simple().to_string()[..10]
    );

    let ep_server = endpoint.clone();
    tokio::spawn(async move {
        let _ = run_local_ipc_server_at(&ep_server, mgr).await;
    });

    tokio::time::sleep(Duration::from_millis(80)).await;

    #[cfg(windows)]
    let mut client = tokio::net::windows::named_pipe::ClientOptions::new()
        .open(&endpoint)
        .expect("connect to Named Pipe");
    #[cfg(unix)]
    let mut client = tokio::net::UnixStream::connect(&endpoint)
        .await
        .expect("connect to Unix Domain Socket");

    write_frame_async(
        &mut client,
        &Envelope::request(
            1,
            MessageBody::Hello {
                client_version: "0.1.0".into(),
                browser: "test".into(),
                auth_token: None,
            },
        ),
    )
    .await
    .unwrap();

    let reply: Envelope = read_frame_async(&mut client).await.unwrap();
    assert_eq!(reply.reply_to, Some(1));
    assert!(matches!(reply.body, MessageBody::Welcome { .. }));

    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(unix)]
    let _ = std::fs::remove_file(&endpoint);
}
