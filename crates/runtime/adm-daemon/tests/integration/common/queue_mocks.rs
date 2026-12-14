#![allow(dead_code)]

use adm_daemon::{run_ws_server_on_listener, DownloadManager, FakeClock};
use adm_ipc::{BatchDownloadItem, MessageBody, QueueCompletionAction, QueueScheduleDto, QueueType};
use adm_platform::{days_from_civil, FakeOsPlatform};
use adm_store::TaskStore;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::{send_req, WsClient};

pub async fn spawn_daemon_with_clock_and_platform(
    download_dir: PathBuf,
    store: TaskStore,
    token: &str,
) -> (SocketAddr, DownloadManager, Arc<FakeClock>, Arc<FakeOsPlatform>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let platform = Arc::new(FakeOsPlatform::new());
    let mgr = DownloadManager::with_platform(
        download_dir,
        token.to_string(),
        addr.port(),
        store,
        platform.clone(),
    )
    .unwrap();
    let d = days_from_civil(2026, 12, 24);
    let clock = Arc::new(FakeClock::with_date(
        2026,
        12,
        24,
        3,
        1,
        0,
        (d * 86_400 + 3600) / 60,
    ));
    mgr.set_clock(clock.clone());
    mgr.set_power_countdown_secs(0);
    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });
    (addr, mgr, clock, platform)
}

pub fn batch_item(url: String, filename: &str) -> BatchDownloadItem {
    BatchDownloadItem {
        url,
        filename: Some(filename.into()),
        referer: None,
        cookies: None,
        user_agent: None,
        username: None,
        password: None,
        description: None,
        headers: HashMap::new(),
    }
}

pub async fn create_queue_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    name: &str,
    queue_type: QueueType,
    max_concurrent: usize,
    sync_interval_mins: Option<u32>,
) -> String {
    *seq += 1;
    let rep = send_req(
        ws,
        *seq,
        MessageBody::CreateQueue {
            name: name.into(),
            max_concurrent: Some(max_concurrent),
            queue_type,
            sync_interval_mins,
        },
    )
    .await;
    let MessageBody::QueueList { queues } = rep.body else {
        panic!("expected QueueList, got {:?}", rep.body);
    };
    queues
        .iter()
        .find(|q| q.name == name)
        .expect("created queue should exist")
        .queue_id
        .clone()
}

#[allow(clippy::too_many_arguments)]
pub async fn configure_queue_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    queue_id: &str,
    retry_interval_secs: Option<u64>,
    max_retries: Option<u32>,
    schedule: Option<QueueScheduleDto>,
    completion_action: Option<QueueCompletionAction>,
    completion_command: Option<String>,
    force_shutdown: Option<bool>,
) {
    *seq += 1;
    let rep = send_req(
        ws,
        *seq,
        MessageBody::ConfigureQueue {
            queue_id: queue_id.into(),
            name: None,
            queue_type: None,
            max_concurrent: None,
            sync_interval_mins: None,
            retry_interval_secs,
            max_retries,
            schedule,
            completion_action,
            completion_command,
            force_shutdown,
        },
    )
    .await;
    assert!(matches!(rep.body, MessageBody::QueueList { .. }));
}

pub async fn batch_enqueue_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    items: Vec<BatchDownloadItem>,
    queue_id: Option<String>,
) -> Vec<String> {
    *seq += 1;
    let rep = send_req(
        ws,
        *seq,
        MessageBody::BatchDownloadFiles {
            items,
            queue_id,
            category: None,
        },
    )
    .await;
    let MessageBody::BatchDownloadResult { task_ids, .. } = rep.body else {
        panic!("expected BatchDownloadResult, got {:?}", rep.body);
    };
    task_ids
}

#[derive(Clone, Default)]
pub struct RetryMockState {
    pub flaky_hits: Arc<AtomicUsize>,
    pub gone_hits: Arc<AtomicUsize>,
    pub always500_hits: Arc<AtomicUsize>,
    pub rate429_hits: Arc<AtomicUsize>,
}

pub async fn spawn_retry_mock_server(state: RetryMockState, payload: Arc<Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let st = state.clone();
            let body = payload.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return; };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let ok_resp = || {
                    let mut h = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .into_bytes();
                    h.extend_from_slice(&body);
                    h
                };
                let resp = match path {
                    "/flaky.bin" => {
                        if st.flaky_hits.fetch_add(1, Ordering::SeqCst) == 0 {
                            b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
                        } else {
                            ok_resp()
                        }
                    }
                    "/fast.bin" => ok_resp(),
                    "/gone404.bin" => {
                        st.gone_hits.fetch_add(1, Ordering::SeqCst);
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
                    }
                    "/always500.bin" => {
                        st.always500_hits.fetch_add(1, Ordering::SeqCst);
                        b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
                    }
                    "/rate429.bin" => {
                        st.rate429_hits.fetch_add(1, Ordering::SeqCst);
                        b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
                    }
                    _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                };
                let _ = sock.write_all(&resp).await;
                let _ = sock.shutdown().await;
            });
        }
    });
    format!("http://{addr}")
}

#[derive(Clone)]
pub struct SyncRoute {
    pub body: Vec<u8>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub omit_content_length: bool,
    pub get_hits: usize,
    pub head_hits: usize,
}

pub async fn spawn_sync_mock_server(routes: Arc<Mutex<HashMap<String, SyncRoute>>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return; };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut parts = req.lines().next().unwrap_or("").split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let path = parts.next().unwrap_or("/");
                let snap = {
                    let mut map = routes.lock().unwrap();
                    map.get_mut(path).map(|r| {
                        if method == "HEAD" { r.head_hits += 1; } else { r.get_hits += 1; }
                        r.clone()
                    })
                };
                let Some(r) = snap else {
                    let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    return;
                };
                let mut hdr = String::from("HTTP/1.1 200 OK\r\n");
                if let Some(etag) = &r.etag {
                    hdr.push_str(&format!("ETag: {etag}\r\n"));
                }
                if let Some(lm) = &r.last_modified {
                    hdr.push_str(&format!("Last-Modified: {lm}\r\n"));
                }
                if !r.omit_content_length {
                    hdr.push_str(&format!("Content-Length: {}\r\n", r.body.len()));
                }
                hdr.push_str("Connection: close\r\n\r\n");
                let _ = sock.write_all(hdr.as_bytes()).await;
                if method != "HEAD" {
                    let _ = sock.write_all(&r.body).await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });
    format!("http://{addr}")
}
