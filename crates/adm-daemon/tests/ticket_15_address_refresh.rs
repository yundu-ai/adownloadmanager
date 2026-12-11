mod common;

use adm_ipc::{Envelope, MessageBody, RemuxBackendPreference};
use adm_media::parse_boxes;
use common::{
    connect_ws, list_tasks, make_fmp4_init, make_fmp4_seg, make_payload, send_req,
    spawn_test_daemon, temp_test_dir, wait_for_tasks_completed,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn spawn_expiring_file_server(
    payload: Arc<Vec<u8>>,
    cutoff_bytes: usize,
) -> (String, String, Arc<Mutex<Vec<(u64, u64)>>>, Arc<Mutex<Option<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let v2_ranges = Arc::new(Mutex::new(Vec::<(u64, u64)>::new()));
    let v2_cookie = Arc::new(Mutex::new(None::<String>));

    let ranges_srv = v2_ranges.clone();
    let cookie_srv = v2_cookie.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let data = payload.clone();
            let ranges_log = ranges_srv.clone();
            let cookie_log = cookie_srv.clone();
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
                    if let Some(c) = line
                        .strip_prefix("cookie: ")
                        .or_else(|| line.strip_prefix("Cookie: "))
                    {
                        if path.starts_with("/v2/") {
                            *cookie_log.lock().unwrap() = Some(c.trim().to_string());
                        }
                    }
                }

                let total = data.len() as u64;
                let (start, end) = range.unwrap_or((0, total - 1));
                let is_probe = start == 0 && end == 0;

                if path.starts_with("/v1/") {
                    // Expire /v1/ once client reaches or passes cutoff_bytes.
                    if !is_probe && start as usize >= cutoff_bytes {
                        let _ = sock
                            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                        let _ = sock.shutdown().await;
                        return;
                    }
                    let slice = &data[start as usize..=end as usize];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"v1-old-etag\"\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    if is_probe {
                        let _ = sock.write_all(slice).await;
                    } else {
                        // Send up to cutoff_bytes then abruptly drop connection so retries hit 403!
                        let max_send = cutoff_bytes.saturating_sub(start as usize).min(slice.len());
                        for chunk in slice[..max_send].chunks(16 * 1024) {
                            if sock.write_all(chunk).await.is_err() {
                                return;
                            }
                            sleep(Duration::from_millis(20)).await;
                        }
                    }
                } else if path.starts_with("/v2/") {
                    if !is_probe {
                        ranges_log.lock().unwrap().push((start, end));
                    }
                    let slice = &data[start as usize..=end as usize];
                    // Intentionally return a DIFFERENT ETag to prove Address Refresh handles mirror ETag rotation!
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"v2-fresh-etag\"\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(slice).await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    (
        format!("http://{addr}/v1/archive.bin"),
        format!("http://{addr}/v2/archive.bin?sig=fresh"),
        v2_ranges,
        v2_cookie,
    )
}

#[tokio::test]
async fn file_download_expires_403_and_address_refresh_resumes_remaining_bytes_only() {
    let dir = temp_test_dir("t15_file_refresh");
    let token = "tok_t15_file";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let payload = Arc::new(make_payload(151, 256 * 1024));
    let cutoff = 128 * 1024;
    let (v1_url, v2_url, v2_ranges, v2_cookie) =
        spawn_expiring_file_server(payload.clone(), cutoff).await;

    let mut gui_ws = connect_ws(addr, token).await;
    let mut ext_ws = connect_ws(addr, token).await;

    let mut headers = HashMap::new();
    headers.insert("Referer".into(), "https://drive.example.com/files/15".into());
    let dec = send_req(
        &mut gui_ws,
        1,
        MessageBody::DownloadFile {
            url: v1_url,
            filename: Some("signed_pack.bin".into()),
            headers,
            max_connections: Some(1),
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
        task_id: Some(task_id),
        ..
    } = dec.body
    else {
        panic!("expected task_id");
    };

    // Wait until /v1/ fails with 403 after persisting partial bytes to .admpart + checkpoint.
    timeout(Duration::from_secs(15), async {
        while let Some(Ok(Message::Text(txt))) = gui_ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: tid,
                status,
                ..
            } = env.body
            {
                if tid == task_id && status.starts_with("failed:") {
                    return;
                }
            }
        }
        panic!("WS closed before failure");
    })
    .await
    .expect("timed out waiting for 403 expiry");

    // 1. Trigger BeginAddressRefresh -> extension receives AddressRefreshStarted with Referer.
    let begin = send_req(
        &mut gui_ws,
        2,
        MessageBody::BeginAddressRefresh {
            task_id: task_id.clone(),
        },
    )
    .await;
    assert!(matches!(begin.body, MessageBody::Ack { ok: true, .. }));

    let started_referer = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ext_ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::AddressRefreshStarted {
                task_id: tid,
                referer,
                ..
            } = env.body
            {
                if tid == task_id {
                    return referer;
                }
            }
        }
        panic!("WS closed before AddressRefreshStarted");
    })
    .await
    .expect("timed out waiting for AddressRefreshStarted");
    assert_eq!(
        started_referer.as_deref(),
        Some("https://drive.example.com/files/15")
    );

    // 2. Test CancelAddressRefresh clears waiting state, then re-begin for actual completion.
    let cancel = send_req(
        &mut gui_ws,
        3,
        MessageBody::CancelAddressRefresh {
            task_id: task_id.clone(),
        },
    )
    .await;
    assert!(matches!(cancel.body, MessageBody::Ack { ok: true, .. }));
    let mut seq = 4u64;
    let tasks = list_tasks(&mut gui_ws, &mut seq).await;
    assert!(!tasks[0].awaiting_address_refresh);

    seq += 1;
    let _ = send_req(
        &mut gui_ws,
        seq,
        MessageBody::BeginAddressRefresh {
            task_id: task_id.clone(),
        },
    )
    .await;

    // 3. Extension completes refresh with fresh URL + fresh Cookie -> task resumes & completes!
    let done = send_req(
        &mut ext_ws,
        10,
        MessageBody::CompleteAddressRefresh {
            task_id: task_id.clone(),
            new_url: v2_url,
            headers: HashMap::new(),
            referer: Some("https://drive.example.com/files/15".into()),
            cookies: Some("session=fresh_token_2026".into()),
            user_agent: None,
            method: None,
            post_body_b64: None,
        },
    )
    .await;
    assert!(matches!(
        done.body,
        MessageBody::DownloadDecision { accepted: true, .. }
    ));

    wait_for_tasks_completed(&mut gui_ws, std::slice::from_ref(&task_id), Duration::from_secs(10))
        .await;

    // Final file must be 100% byte-identical, fresh Cookie sent, and v2 NEVER re-downloaded byte 0!
    let out_file = dir.join("General").join("signed_pack.bin");
    assert_eq!(std::fs::read(&out_file).unwrap(), *payload);
    assert_eq!(
        v2_cookie.lock().unwrap().as_deref(),
        Some("session=fresh_token_2026")
    );
    let fetched_ranges = v2_ranges.lock().unwrap().clone();
    assert!(!fetched_ranges.is_empty());
    assert!(
        fetched_ranges.iter().all(|(start, _)| *start >= cutoff as u64),
        "refreshed URL must only fetch remaining bytes >= {cutoff}, got {fetched_ranges:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn media_hls_expires_403_and_address_refresh_reuses_persisted_fragments() {
    let dir = temp_test_dir("t15_media_refresh");
    let token = "tok_t15_media";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let init = make_fmp4_init(1);
    let seg0 = make_fmp4_seg(1, 1, 0x31, 1024);
    let seg1 = make_fmp4_seg(1, 2, 0x32, 1024);
    let seg2 = make_fmp4_seg(1, 3, 0x33, 1024);
    let m3u8 = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:4\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:4.0,\nseg0.m4s\n#EXTINF:4.0,\nseg1.m4s\n#EXTINF:4.0,\nseg2.m4s\n#EXT-X-ENDLIST\n";

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let srv_addr = listener.local_addr().unwrap();
    let req_counts = Arc::new(Mutex::new(HashMap::<String, usize>::new()));
    let counts_srv = req_counts.clone();
    let mut routes = HashMap::new();
    for prefix in ["/v1", "/v2"] {
        routes.insert(format!("{prefix}/index.m3u8"), m3u8.as_bytes().to_vec());
        routes.insert(format!("{prefix}/init.mp4"), init.clone());
        routes.insert(format!("{prefix}/seg0.m4s"), seg0.clone());
        routes.insert(format!("{prefix}/seg1.m4s"), seg1.clone());
        routes.insert(format!("{prefix}/seg2.m4s"), seg2.clone());
    }
    let routes = Arc::new(routes);

    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            let counts = counts_srv.clone();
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
                    .unwrap_or("/")
                    .to_string();
                *counts.lock().unwrap().entry(path.clone()).or_insert(0) += 1;

                if path == "/v1/seg2.m4s" {
                    let _ = sock
                        .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                } else if let Some(body) = routes.get(&path) {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(body).await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    let mut ws = connect_ws(addr, token).await;
    // Set host concurrency=1 so seg0 and seg1 finish deterministically before seg2 hits 403.
    let snap = send_req(&mut ws, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.default_max_connections = 1;
    let _ = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;

    let dec = send_req(
        &mut ws,
        3,
        MessageBody::DownloadMedia {
            manifest_url: format!("http://{srv_addr}/v1/index.m3u8"),
            filename: Some("expiring_video.mp4".into()),
            headers: HashMap::new(),
            remux_backend: RemuxBackendPreference::Native,
            selection: None,
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        task_id: Some(task_id),
        ..
    } = dec.body
    else {
        panic!("expected task_id");
    };

    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: tid,
                status,
                ..
            } = env.body
            {
                if tid == task_id && status.starts_with("failed:") {
                    return;
                }
            }
        }
        panic!("WS closed before media failure");
    })
    .await
    .expect("timed out waiting for HLS 403 expiry");

    // Address Refresh to /v2/index.m3u8 -> must skip /v2/init.mp4, /v2/seg0.m4s, /v2/seg1.m4s!
    let _ = send_req(
        &mut ws,
        4,
        MessageBody::BeginAddressRefresh {
            task_id: task_id.clone(),
        },
    )
    .await;
    let _ = send_req(
        &mut ws,
        5,
        MessageBody::CompleteAddressRefresh {
            task_id: task_id.clone(),
            new_url: format!("http://{srv_addr}/v2/index.m3u8"),
            headers: HashMap::new(),
            referer: None,
            cookies: None,
            user_agent: None,
            method: None,
            post_body_b64: None,
        },
    )
    .await;

    wait_for_tasks_completed(&mut ws, &[task_id], Duration::from_secs(10)).await;

    let counts = req_counts.lock().unwrap().clone();
    assert_eq!(counts.get("/v2/init.mp4"), None, "init must be reused from disk");
    assert_eq!(counts.get("/v2/seg0.m4s"), None, "seg0 must be reused from disk");
    assert_eq!(counts.get("/v2/seg1.m4s"), None, "seg1 must be reused from disk");
    assert_eq!(counts.get("/v2/seg2.m4s"), Some(&1), "only missing seg2 should be fetched");

    let out_file = dir.join("Video").join("expiring_video.mp4");
    let boxes = parse_boxes(&std::fs::read(&out_file).unwrap()).unwrap();
    assert_eq!(boxes.iter().filter(|b| &b.box_type == b"moof").count(), 3);

    let _ = std::fs::remove_dir_all(&dir);
}
