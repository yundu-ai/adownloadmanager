use adm_core::auth::crypto::base64_encode;
use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{Envelope, HostConnectionRule, MessageBody};
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_t04_e2e_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

async fn spawn_test_daemon(
    download_dir: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager, TaskStore) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        download_dir,
        token.to_string(),
        addr.port(),
        store.clone(),
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();
    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });
    (addr, mgr, store)
}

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

async fn wait_task_completed(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    task_id: &str,
) {
    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: ref tid,
                ref status,
                ..
            } = env.body
            {
                if tid == task_id {
                    if status == "completed" {
                        return;
                    }
                    if status.starts_with("failed:") {
                        panic!("task {task_id} failed: {status}");
                    }
                }
            }
        }
        panic!("WS closed before task {task_id} completed");
    })
    .await
    .expect("timed out waiting for task completion");
}

async fn spawn_concurrency_tracking_server(
    payload: Arc<Vec<u8>>,
) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let active_srv = active.clone();
    let peak_srv = peak.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let data = payload.clone();
            let active = active_srv.clone();
            let peak = peak_srv.clone();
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
                let is_probe = slice.len() == 1;

                if !is_probe {
                    let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(cur, Ordering::SeqCst);
                }

                let hdr = format!(
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"host-limit-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                for chunk in slice.chunks(32 * 1024) {
                    if !is_probe {
                        sleep(Duration::from_millis(20)).await;
                    }
                    if sock.write_all(chunk).await.is_err() {
                        break;
                    }
                }
                let _ = sock.shutdown().await;

                if !is_probe {
                    active.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
    });

    (format!("http://{addr}/limited.bin"), peak)
}

async fn spawn_post_echo_server(expected_body: Vec<u8>, payload: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let exp = expected_body.clone();
            let data = payload.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                let header_end = loop {
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                };
                let head = String::from_utf8_lossy(&buf[..header_end - 4]);
                let first_line = head.lines().next().unwrap_or("");
                let mut content_len = 0usize;
                for line in head.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                let mut body = buf[header_end..].to_vec();
                while body.len() < content_len {
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&tmp[..n]);
                }
                body.truncate(content_len);

                if !first_line.starts_with("POST /submit ") || body != exp {
                    let _ = sock
                        .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&data).await;
                let _ = sock.shutdown().await;
            });
        }
    });

    format!("http://{addr}/submit")
}

#[tokio::test]
async fn host_connection_limit_and_post_download_over_websocket_e2e() {
    let dir = temp_dir("host_rules_post");
    let token = "abcdef0123456789abcdef0123456789";
    let (ws_addr, _mgr, store) = spawn_test_daemon(dir.clone(), token).await;

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{ws_addr}/?token={token}"))
        .await
        .expect("connect WS client");

    // 1. Configure per-domain rule: 127.0.0.1 -> max 2 connections (plus proxy_mode=direct)
    let snap = send_and_wait_reply(&mut ws, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.proxy_mode = "direct".into();
    settings.default_max_connections = 8;
    settings.host_connection_rules = vec![HostConnectionRule {
        pattern: "127.0.0.1".into(),
        max_connections: 2,
    }];
    let upd = send_and_wait_reply(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;
    assert!(matches!(upd.body, MessageBody::SettingsUpdated { .. }));

    // 2. Request 8 connections to 127.0.0.1 -> must be clamped to 2 by host rule!
    let big_payload: Vec<u8> = (0..(1536 * 1024))
        .map(|i| ((i * 23 + 9) & 0xFF) as u8)
        .collect();
    let (limited_url, peak_conns) =
        spawn_concurrency_tracking_server(Arc::new(big_payload.clone())).await;

    let dec = send_and_wait_reply(
        &mut ws,
        3,
        MessageBody::DownloadFile {
            url: limited_url,
            filename: Some("clamped.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(8),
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
        task_id: Some(clamped_tid),
        ..
    } = dec.body
    else {
        panic!("expected accepted DownloadDecision");
    };

    wait_task_completed(&mut ws, &clamped_tid).await;
    assert_eq!(
        std::fs::read(dir.join("General").join("clamped.bin")).unwrap(),
        big_payload
    );
    let observed_peak = peak_conns.load(Ordering::SeqCst);
    assert!(
        observed_peak >= 1 && observed_peak <= 2,
        "expected peak concurrent connections <= 2 due to host rule, got {observed_peak}"
    );
    let stored = store.get_task(&clamped_tid).unwrap().unwrap();
    assert_eq!(stored.max_connections, 2);

    // 3. Submit POST DownloadFile over WebSocket IPC
    let form_body = b"report=q4&format=csv".to_vec();
    let post_payload = b"col1,col2\n100,200\n300,400\n".to_vec();
    let post_url = spawn_post_echo_server(form_body.clone(), post_payload.clone()).await;

    let mut post_headers = HashMap::new();
    post_headers.insert(
        "Content-Type".into(),
        "application/x-www-form-urlencoded".into(),
    );

    let post_dec = send_and_wait_reply(
        &mut ws,
        4,
        MessageBody::DownloadFile {
            url: post_url,
            filename: Some("report.csv".into()),
            headers: post_headers,
            max_connections: None,
            speed_limit_bps: None,
            conflict_policy: None,
            method: Some("POST".into()),
            post_body_b64: Some(base64_encode(&form_body)),
            expected_checksum: None,
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        accepted: true,
        task_id: Some(post_tid),
        ..
    } = post_dec.body
    else {
        panic!("expected accepted POST DownloadDecision");
    };

    wait_task_completed(&mut ws, &post_tid).await;
    let stored_post = store.get_task(&post_tid).unwrap().unwrap();
    assert_eq!(std::fs::read(&stored_post.output_path).unwrap(), post_payload);
    assert_eq!(stored_post.method, "POST");
    assert_eq!(
        stored_post.post_body_b64.as_deref(),
        Some(base64_encode(&form_body).as_str())
    );

    let _ = std::fs::remove_dir_all(&dir);
}
