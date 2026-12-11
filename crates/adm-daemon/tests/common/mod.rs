#![allow(dead_code, unused_imports)]

mod grabber_mocks;
mod queue_mocks;
mod throttled;
mod ticket_08_mocks;
mod zip_fixture;
pub use grabber_mocks::{
    cookie_route, route, spawn_filter_and_external_sites, spawn_grabber_mock_server,
    spawn_mirror_and_vault_site, wait_grabber_project_state, GrabberMockRoute,
};
pub use queue_mocks::{
    batch_enqueue_ws, batch_item, configure_queue_ws, create_queue_ws,
    spawn_daemon_with_clock_and_platform, spawn_retry_mock_server, spawn_sync_mock_server,
    RetryMockState, SyncRoute,
};
pub use throttled::{make_payload, ThrottledServer};
pub use ticket_08_mocks::{
    count_prefetch_tmp_files, get_settings_ws, offer_get_ws, respond_offer_ws,
    spawn_inspectable_range_server, submit_file_ws, update_settings_ws, wait_for_offer_prefetch,
    wait_for_status, InspectableServerState, RecordedRequest,
};
pub use zip_fixture::build_test_zip;

use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{Envelope, MessageBody, TaskStatusDto};
use adm_media::Mp4Box;
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout, Duration, Instant};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub type WsClient = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_it_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub async fn spawn_test_daemon(
    download_dir: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager, TaskStore) {
    let store = TaskStore::open_in_memory().unwrap();
    let (addr, mgr) = spawn_daemon_with_store(download_dir, store.clone(), token).await;
    (addr, mgr, store)
}

pub async fn spawn_daemon_with_store(
    download_dir: PathBuf,
    store: TaskStore,
    token: &str,
) -> (SocketAddr, DownloadManager) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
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

pub async fn connect_ws(addr: SocketAddr, token: &str) -> WsClient {
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/?token={token}"))
        .await
        .expect("connect WS client");
    ws
}

pub async fn send_and_wait_reply(ws: &mut WsClient, seq: u64, body: MessageBody) -> Envelope {
    send_req(ws, seq, body).await
}

pub async fn send_req(ws: &mut WsClient, seq: u64, body: MessageBody) -> Envelope {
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

pub async fn list_tasks(ws: &mut WsClient, seq: &mut u64) -> Vec<TaskStatusDto> {
    *seq += 1;
    let env = send_req(ws, *seq, MessageBody::ListTasks).await;
    match env.body {
        MessageBody::TaskList { tasks } => tasks,
        other => panic!("expected TaskList, got {other:?}"),
    }
}

pub async fn wait_for_tasks_completed(
    ws: &mut WsClient,
    task_ids: &[String],
    max_wait: Duration,
) -> HashMap<String, Instant> {
    let mut completed = HashMap::new();
    timeout(max_wait, async {
        while completed.len() < task_ids.len() {
            let Some(Ok(Message::Text(txt))) = ws.next().await else {
                panic!("WS closed before tasks completed");
            };
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id, status, ..
            } = env.body
            {
                if task_ids.contains(&task_id) && status.starts_with("completed") {
                    completed.entry(task_id).or_insert_with(Instant::now);
                }
            }
        }
    })
    .await
    .expect("timed out waiting for tasks to complete");
    completed
}

/// Mock HTTP/1.1 Range server streaming in 16 KiB chunks (optionally delaying initial chunks).
pub async fn spawn_mock_range_server(
    payload: Arc<Vec<u8>>,
    initial_chunk_delay_ms: u64,
    delayed_chunks: usize,
) -> String {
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
                let is_probe = slice.len() == 1;
                let hdr = format!(
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"t03-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                if sock.write_all(hdr.as_bytes()).await.is_err() {
                    return;
                }
                for (idx, chunk) in slice.chunks(16 * 1024).enumerate() {
                    if !is_probe && initial_chunk_delay_ms > 0 && idx < delayed_chunks {
                        sleep(Duration::from_millis(initial_chunk_delay_ms)).await;
                    }
                    if sock.write_all(chunk).await.is_err() {
                        return;
                    }
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    format!("http://{addr}/payload.bin")
}

pub fn make_fmp4_init(track_id: u32) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5mp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[96..100].copy_from_slice(&(track_id + 1).to_be_bytes());
    let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&track_id.to_be_bytes());
    let trak = Mp4Box::new(*b"trak", Mp4Box::new(*b"tkhd", tkhd_p).serialize());

    let mut trex_p = vec![0u8; 24];
    trex_p[4..8].copy_from_slice(&track_id.to_be_bytes());
    trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
    let mvex = Mp4Box::new(*b"mvex", Mp4Box::new(*b"trex", trex_p).serialize());

    let mut moov_p = Vec::new();
    for b in [mvhd, trak, mvex] {
        moov_p.extend_from_slice(&b.serialize());
    }
    let moov = Mp4Box::new(*b"moov", moov_p);

    let mut out = Vec::new();
    out.extend_from_slice(&ftyp.serialize());
    out.extend_from_slice(&moov.serialize());
    out
}

pub fn make_fmp4_seg(track_id: u32, seq: u32, fill: u8, payload_len: usize) -> Vec<u8> {
    let mut mfhd_p = vec![0u8; 8];
    mfhd_p[4..8].copy_from_slice(&seq.to_be_bytes());
    let mut tfhd_p = vec![0u8; 8];
    tfhd_p[4..8].copy_from_slice(&track_id.to_be_bytes());
    let traf = Mp4Box::new(*b"traf", Mp4Box::new(*b"tfhd", tfhd_p).serialize());
    let mut moof_p = Vec::new();
    moof_p.extend_from_slice(&Mp4Box::new(*b"mfhd", mfhd_p).serialize());
    moof_p.extend_from_slice(&traf.serialize());
    let moof = Mp4Box::new(*b"moof", moof_p);
    let mdat = Mp4Box::new(*b"mdat", vec![fill; payload_len]);
    let mut out = Vec::new();
    out.extend_from_slice(&moof.serialize());
    out.extend_from_slice(&mdat.serialize());
    out
}

pub async fn spawn_static_media_server(routes: HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                if let Some(body) = routes.get(path) {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    if sock.write_all(hdr.as_bytes()).await.is_err() {
                        return;
                    }
                    for chunk in body.chunks(16 * 1024) {
                        if sock.write_all(chunk).await.is_err() {
                            return;
                        }
                    }
                } else {
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });
    format!("http://{addr}")
}
