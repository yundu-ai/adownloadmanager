mod common;

use adm_core::{build_basic_header, parse_http_date};
use adm_ipc::{MessageBody, SiteLogin};
use common::{
    build_test_zip, connect_ws, send_req, spawn_test_daemon, temp_test_dir,
    wait_for_tasks_completed,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

fn parse_range(req: &str, total: u64) -> Option<(u64, u64)> {
    for line in req.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("range: bytes=") {
            if let Some((s, e)) = rest.trim().split_once('-') {
                let start = s.parse::<u64>().ok()?;
                let end = if e.is_empty() {
                    total.saturating_sub(1)
                } else {
                    e.parse::<u64>().ok()?.min(total.saturating_sub(1))
                };
                if start <= end {
                    return Some((start, end));
                }
            }
        }
    }
    None
}

fn find_header(req: &str, name: &str) -> Option<String> {
    let prefix = format!("{}:", name.to_ascii_lowercase());
    for line in req.lines().skip(1) {
        if line.to_ascii_lowercase().starts_with(&prefix) {
            return line.split_once(':').map(|(_, v)| v.trim().to_string());
        }
    }
    None
}

#[tokio::test]
async fn ws_preview_remote_zip_uses_site_login_and_skips_middle_payloads() {
    let big_file: Vec<u8> = (0..(180 * 1024)).map(|i| ((i * 11) & 0xFF) as u8).collect();
    let notes = b"release notes v2";
    let (zip_data, payload_ranges) = build_test_zip(&[
        ("src/", &[]),
        ("src/main.bin", &big_file),
        ("NOTES.txt", notes),
    ]);
    let zip_arc = Arc::new(zip_data);
    let seen_ranges: Arc<Mutex<Vec<(u64, u64)>>> = Arc::new(Mutex::new(Vec::new()));
    let expected_auth = build_basic_header("zipuser", "zippass");

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let http_addr = listener.local_addr().unwrap();

    let sz = zip_arc.clone();
    let sr = seen_ranges.clone();
    let auth_val = expected_auth.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let zip = sz.clone();
            let ranges = sr.clone();
            let auth_val = auth_val.clone();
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

                if path.starts_with("/archives/") {
                    let got_auth = find_header(&req, "authorization");
                    if got_auth.as_deref() != Some(auth_val.as_str()) {
                        let _ = sock
                            .write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"Archives\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                        let _ = sock.shutdown().await;
                        return;
                    }
                }

                if path == "/archives/release.zip" {
                    let total = zip.len() as u64;
                    let (start, end) = parse_range(&req, total).unwrap_or((0, total - 1));
                    ranges.lock().unwrap().push((start, end));
                    let slice = &zip[start as usize..=end as usize];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(slice).await;
                } else {
                    let body = b"not a zip file content";
                    let total = body.len() as u64;
                    let (start, end) = parse_range(&req, total).unwrap_or((0, total - 1));
                    let slice = &body[start as usize..=end as usize];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(slice).await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    let dl_dir = temp_test_dir("t04_ws_zip");
    let (ws_addr, _mgr, _store) = spawn_test_daemon(dl_dir.clone(), "tok-t04-zip").await;
    let mut ws = connect_ws(ws_addr, "tok-t04-zip").await;

    // Configure directory-scoped SiteLogin via WS UpdateSettings.
    let snap = send_req(&mut ws, 1, MessageBody::GetSettings).await;
    let mut settings = match snap.body {
        MessageBody::SettingsSnapshot { settings, .. } => settings,
        other => panic!("expected SettingsSnapshot, got {other:?}"),
    };
    settings.site_logins.push(SiteLogin {
        pattern: "127.0.0.1".into(),
        path_prefix: "/archives/".into(),
        protocol: "http".into(),
        username: "zipuser".into(),
        password: "zippass".into(),
        domain: None,
    });
    let upd = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;
    assert!(matches!(upd.body, MessageBody::SettingsUpdated { .. }));

    // Send PreviewRemoteZip over WebSocket IPC.
    let zip_url = format!("http://{http_addr}/archives/release.zip");
    let reply = send_req(
        &mut ws,
        3,
        MessageBody::PreviewRemoteZip {
            url: zip_url.clone(),
            headers: HashMap::new(),
            proxy_override: None,
        },
    )
    .await;

    match reply.body {
        MessageBody::RemoteZipPreviewResult {
            url,
            total_bytes,
            entries,
        } => {
            assert_eq!(url, zip_url);
            assert_eq!(total_bytes, zip_arc.len() as u64);
            assert_eq!(entries.len(), 3);
            assert_eq!(entries[0].path, "src/");
            assert!(entries[0].is_dir);
            assert_eq!(entries[1].path, "src/main.bin");
            assert_eq!(entries[1].uncompressed_size, big_file.len() as u64);
            assert_eq!(entries[2].path, "NOTES.txt");
            assert_eq!(entries[2].uncompressed_size, notes.len() as u64);
        }
        other => panic!("expected RemoteZipPreviewResult, got {other:?}"),
    }

    // Confirm middle payload bytes of `src/main.bin` were NEVER requested.
    let (_, p_start, p_end) = payload_ranges
        .iter()
        .find(|(n, _, _)| n == "src/main.bin")
        .unwrap();
    // Middle window [p_start + 100 .. p_end - 70000) is strictly outside probe(0-0) and 65557 tail.
    let mid_start = p_start + 100;
    let mid_end = p_end - 70_000;
    for &(s, e) in seen_ranges.lock().unwrap().iter() {
        assert!(
            !(s < mid_end && (e + 1) > mid_start),
            "unexpected request range {s}-{e} hit middle payload [{mid_start}, {mid_end})"
        );
    }

    // Non-ZIP URL returns structured zip_preview_failed error.
    let err_reply = send_req(
        &mut ws,
        4,
        MessageBody::PreviewRemoteZip {
            url: format!("http://{http_addr}/plain.txt"),
            headers: HashMap::new(),
            proxy_override: None,
        },
    )
    .await;
    match err_reply.body {
        MessageBody::Error { code, .. } => assert_eq!(code, "zip_preview_failed"),
        other => panic!("expected zip_preview_failed Error, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&dl_dir);
}

#[tokio::test]
async fn ws_timestamp_settings_wire_set_file_mtime_and_ignore_mtime_on_resume() {
    let payload: Vec<u8> = (0..(256 * 1024)).map(|i| ((i * 23 + 11) & 0xFF) as u8).collect();
    let data = Arc::new(payload.clone());
    let server_lm = Arc::new(Mutex::new("Fri, 15 May 2020 10:20:30 GMT".to_string()));
    let resume_ranges: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    let slow_mode = Arc::new(Mutex::new(true));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let http_addr = listener.local_addr().unwrap();

    let sd = data.clone();
    let slm = server_lm.clone();
    let sr = resume_ranges.clone();
    let sm = slow_mode.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let data = sd.clone();
            let lm = slm.clone();
            let ranges = sr.clone();
            let slow = sm.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let total = data.len() as u64;
                let (start, end) = parse_range(&req, total).unwrap_or((0, total - 1));
                let cur_lm = lm.lock().unwrap().clone();
                let is_probe = start == 0 && end == 0;
                if !is_probe {
                    ranges.lock().unwrap().push(start);
                }
                let slice = &data[start as usize..=end as usize];
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nLast-Modified: {cur_lm}\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                if sock.write_all(hdr.as_bytes()).await.is_ok() {
                    let is_slow = *slow.lock().unwrap();
                    for chunk in slice.chunks(16 * 1024) {
                        if !is_probe && is_slow {
                            sleep(Duration::from_millis(30)).await;
                        }
                        if sock.write_all(chunk).await.is_err() {
                            break;
                        }
                    }
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    let dl_dir = temp_test_dir("t04_ws_mtime");
    let (ws_addr, _mgr, _store) = spawn_test_daemon(dl_dir.clone(), "tok-t04-mtime").await;
    let mut ws = connect_ws(ws_addr, "tok-t04-mtime").await;

    // Enable both timestamp controls via WS UpdateSettings.
    let snap = send_req(&mut ws, 1, MessageBody::GetSettings).await;
    let mut settings = match snap.body {
        MessageBody::SettingsSnapshot { settings, .. } => settings,
        other => panic!("expected SettingsSnapshot, got {other:?}"),
    };
    settings.ignore_server_mtime_on_resume = true;
    settings.set_file_mtime_from_server = true;
    let upd = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;
    assert!(matches!(upd.body, MessageBody::SettingsUpdated { .. }));

    // Start download, wait until partial progress arrives, then pause.
    let dec = send_req(
        &mut ws,
        3,
        MessageBody::DownloadFile {
            url: format!("http://{http_addr}/timestamped.bin"),
            filename: Some("timestamped.bin".into()),
            headers: HashMap::new(),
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
    let task_id = match dec.body {
        MessageBody::DownloadDecision {
            accepted: true,
            task_id: Some(id),
            ..
        } => id,
        other => panic!("expected accepted DownloadDecision, got {other:?}"),
    };

    // Wait for partial progress >= 48 KiB before pausing.
    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: adm_ipc::Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: ref tid,
                downloaded_bytes,
                ..
            } = env.body
            {
                if tid == &task_id && downloaded_bytes >= 48 * 1024 {
                    break;
                }
            }
        }
    })
    .await
    .expect("timed out waiting for partial download progress");

    let pause_rep = send_req(
        &mut ws,
        4,
        MessageBody::CancelTask {
            task_id: task_id.clone(),
        },
    )
    .await;
    assert!(matches!(pause_rep.body, MessageBody::Ack { ok: true, .. }));

    // Wait until task transitions to paused and checkpoint is flushed to disk.
    timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: adm_ipc::Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: ref tid,
                ref status,
                ..
            } = env.body
            {
                if tid == &task_id && status == "paused" {
                    break;
                }
            }
        }
    })
    .await
    .expect("timed out waiting for paused state");

    // Mutate server Last-Modified before resuming!
    let updated_lm = "Thu, 14 May 2020 08:00:00 GMT";
    *server_lm.lock().unwrap() = updated_lm.to_string();
    *slow_mode.lock().unwrap() = false;
    resume_ranges.lock().unwrap().clear();

    let resume_rep = send_req(
        &mut ws,
        5,
        MessageBody::ResumeTask {
            task_id: task_id.clone(),
        },
    )
    .await;
    assert!(matches!(resume_rep.body, MessageBody::Ack { ok: true, .. }));

    wait_for_tasks_completed(&mut ws, &[task_id.clone()], Duration::from_secs(10)).await;

    // Verify resume skipped already-downloaded prefix bytes (did not restart at byte 0).
    let ranges = resume_ranges.lock().unwrap();
    assert!(!ranges.is_empty());
    assert!(
        ranges.iter().all(|&s| s > 0),
        "expected resumed Range requests starting > 0, got {:?}",
        *ranges
    );

    // Find finalized output path via ListTasks and verify bytes + server mtime!
    let tasks_env = send_req(&mut ws, 6, MessageBody::ListTasks).await;
    let out_path = match tasks_env.body {
        MessageBody::TaskList { tasks } => tasks
            .into_iter()
            .find(|t| t.task_id == task_id)
            .unwrap()
            .output_path,
        other => panic!("expected TaskList, got {other:?}"),
    };
    assert_eq!(std::fs::read(&out_path).unwrap(), payload);

    let expected_mtime = parse_http_date(updated_lm).unwrap();
    let actual_mtime = std::fs::metadata(Path::new(&out_path))
        .unwrap()
        .modified()
        .unwrap();
    let diff = actual_mtime
        .duration_since(expected_mtime)
        .or_else(|_| expected_mtime.duration_since(actual_mtime))
        .unwrap();
    assert!(
        diff <= Duration::from_secs(1),
        "finalized file mtime mismatch: diff={diff:?}"
    );

    let _ = std::fs::remove_dir_all(&dl_dir);
}
