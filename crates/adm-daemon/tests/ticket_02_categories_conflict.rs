use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{CategoryRule, ConflictPolicy, Envelope, MessageBody, OfferAction};
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

type WsClient = tokio_tungstenite::WebSocketStream<
    tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
>;

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_t02_{tag}_{}_{}",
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

async fn connect_ws(addr: SocketAddr, token: &str) -> WsClient {
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/?token={token}"))
        .await
        .expect("connect WS client");
    ws
}

async fn send_reply(ws: &mut WsClient, seq: u64, body: MessageBody) -> Envelope {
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

async fn submit_file(
    ws: &mut WsClient,
    seq: u64,
    url: &str,
    filename: &str,
    conflict_policy: Option<ConflictPolicy>,
) -> String {
    let reply = send_reply(
        ws,
        seq,
        MessageBody::DownloadFile {
            url: url.to_string(),
            filename: Some(filename.to_string()),
            headers: HashMap::new(),
            max_connections: Some(2),
            speed_limit_bps: None,
            conflict_policy,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
        },
    )
    .await;
    match reply.body {
        MessageBody::DownloadDecision {
            accepted: true,
            task_id: Some(id),
            ..
        } => id,
        other => panic!("expected accepted DownloadDecision, got {other:?}"),
    }
}

async fn wait_terminal(ws: &mut WsClient, task_id: &str) -> (String, String, String) {
    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: ref tid,
                ref filename,
                ref output_path,
                ref status,
                ..
            } = env.body
            {
                if tid == task_id
                    && (status == "completed"
                        || status == "skipped"
                        || status == "conflict"
                        || status.starts_with("failed:"))
                {
                    return (status.clone(), filename.clone(), output_path.clone());
                }
            }
        }
        panic!("WS closed before task {task_id} reached terminal state");
    })
    .await
    .expect("timed out waiting for terminal task progress")
}

async fn spawn_mock_range_server(
    payload: Arc<Vec<u8>>,
    throttle_flag: Option<Arc<AtomicBool>>,
) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let data = payload.clone();
            let throttle = throttle_flag.clone();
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
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"t02-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                if sock.write_all(hdr.as_bytes()).await.is_err() {
                    return;
                }
                for chunk in slice.chunks(8 * 1024) {
                    if !is_probe
                        && throttle
                            .as_ref()
                            .is_some_and(|f| f.load(Ordering::SeqCst))
                    {
                        sleep(Duration::from_millis(60)).await;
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

#[tokio::test]
async fn category_crud_and_auto_subdirectory_archiving() {
    let dir = temp_test_dir("categories");
    let custom_abs_dir = temp_test_dir("custom_abs");
    let token = "aaaa1111bbbb2222cccc3333dddd4444";
    let payload: Vec<u8> = (0..(32 * 1024)).map(|i| (i & 0xFF) as u8).collect();
    let url = spawn_mock_range_server(Arc::new(payload.clone()), None).await;
    let (addr, _mgr) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    // 1. Default seeded categories exist
    let reply = send_reply(&mut ws, 1, MessageBody::ListCategories).await;
    let MessageBody::CategoryList { categories } = reply.body else {
        panic!("expected CategoryList, got {:?}", reply.body);
    };
    let names: Vec<&str> = categories.iter().map(|c| c.name.as_str()).collect();
    for expected in ["Video", "Music", "Compressed", "Programs", "Documents", "General"] {
        assert!(names.contains(&expected), "missing seeded category {expected}");
    }

    // 2. Add custom category "ISO" -> relative subdirectory "DiskImages"
    let upsert = send_reply(
        &mut ws,
        2,
        MessageBody::UpsertCategory {
            category: CategoryRule {
                id: "iso_images".into(),
                name: "ISO".into(),
                extensions: vec!["iso".into(), "img".into()],
                save_dir: "DiskImages".into(),
                sort_order: 5,
            },
        },
    )
    .await;
    let MessageBody::CategoryList { categories } = upsert.body else {
        panic!("expected CategoryList after upsert");
    };
    assert!(categories.iter().any(|c| c.id == "iso_images" && c.save_dir == "DiskImages"));

    // 3. DownloadFile with .zip archives into <dir>/Compressed/
    let tid1 = submit_file(&mut ws, 3, &url, "archive.zip", None).await;
    let (st1, fname1, _) = wait_terminal(&mut ws, &tid1).await;
    assert_eq!(st1, "completed");
    assert_eq!(fname1, "archive.zip");
    assert_eq!(std::fs::read(dir.join("Compressed").join("archive.zip")).unwrap(), payload);

    // 4. OfferDownload with .iso proposes <dir>/DiskImages/ and archives there on StartNow
    let dec2 = send_reply(
        &mut ws,
        4,
        MessageBody::OfferDownload {
            browser_download_id: Some(99),
            url: url.clone(),
            final_url: None,
            filename: Some("ubuntu.iso".into()),
            mime: None,
            file_size: None,
            referer: None,
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: None,
            post_body_b64: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        pending_confirmation: true,
        offer_id: Some(offer_id),
        ..
    } = dec2.body
    else {
        panic!("expected pending confirmation OfferDownload");
    };
    let _ = send_reply(
        &mut ws,
        40,
        MessageBody::RespondDownloadOffer {
            offer_id: offer_id.clone(),
            action: OfferAction::StartNow,
            filename: None,
            category: None,
            save_dir: None,
            queue_id: None,
            conflict_policy: None,
            expected_checksum: None,
        },
    )
    .await;
    let tid2 = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::DownloadOfferResolved {
                offer_id: oid,
                accepted: true,
                task_id: Some(tid),
                ..
            } = env.body
            {
                if oid == offer_id {
                    return tid;
                }
            }
        }
        panic!("WS closed before DownloadOfferResolved");
    })
    .await
    .expect("timed out waiting for DownloadOfferResolved");
    let (st2, _, _) = wait_terminal(&mut ws, &tid2).await;
    assert_eq!(st2, "completed");
    assert_eq!(std::fs::read(dir.join("DiskImages").join("ubuntu.iso")).unwrap(), payload);

    // 5. Edit category to use an absolute directory
    let _ = send_reply(
        &mut ws,
        5,
        MessageBody::UpsertCategory {
            category: CategoryRule {
                id: "iso_images".into(),
                name: "ISO".into(),
                extensions: vec!["iso".into(), "img".into()],
                save_dir: custom_abs_dir.display().to_string(),
                sort_order: 5,
            },
        },
    )
    .await;
    let tid3 = submit_file(&mut ws, 6, &url, "debian.img", None).await;
    let (st3, _, _) = wait_terminal(&mut ws, &tid3).await;
    assert_eq!(st3, "completed");
    assert_eq!(std::fs::read(custom_abs_dir.join("debian.img")).unwrap(), payload);

    // 6. Delete custom category -> fallback to General subdirectory
    let del = send_reply(&mut ws, 7, MessageBody::DeleteCategory { id: "iso_images".into() }).await;
    let MessageBody::CategoryList { categories } = del.body else {
        panic!("expected CategoryList after delete");
    };
    assert!(!categories.iter().any(|c| c.id == "iso_images"));

    let tid4 = submit_file(&mut ws, 8, &url, "fallback.iso", None).await;
    let (st4, _, _) = wait_terminal(&mut ws, &tid4).await;
    assert_eq!(st4, "completed");
    assert_eq!(std::fs::read(dir.join("General").join("fallback.iso")).unwrap(), payload);

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&custom_abs_dir);
}

#[tokio::test]
async fn admpart_temp_file_lifecycle_and_resume() {
    let dir = temp_test_dir("admpart");
    let token = "bbbb1111cccc2222dddd3333eeee4444";
    let payload: Vec<u8> = (0..(256 * 1024))
        .map(|i| ((i * 29 + 13) & 0xFF) as u8)
        .collect();
    let throttle = Arc::new(AtomicBool::new(true));
    let url = spawn_mock_range_server(Arc::new(payload.clone()), Some(throttle.clone())).await;
    let (addr, _mgr) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    let task_id = submit_file(&mut ws, 1, &url, "movie.mp4", None).await;
    let final_path = dir.join("Video").join("movie.mp4");
    let part_path = dir.join("Video").join("movie.mp4.admpart");
    let cp_path = dir.join("Video").join("movie.mp4.admpart.adm.json");

    timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: ref tid,
                downloaded_bytes,
                ref status,
                ..
            } = env.body
            {
                if tid == &task_id && status == "downloading" && downloaded_bytes > 0 {
                    return;
                }
            }
        }
        panic!("WS closed before downloading progress");
    })
    .await
    .expect("should observe in-progress download");

    assert!(part_path.exists(), ".admpart must exist during active download");
    assert!(!final_path.exists(), "final target must NOT exist before completion");

    let cancel = send_reply(&mut ws, 2, MessageBody::CancelTask { task_id: task_id.clone() }).await;
    assert!(matches!(cancel.body, MessageBody::Ack { ok: true, .. }));
    sleep(Duration::from_millis(200)).await;

    assert!(part_path.exists(), ".admpart must persist after pause");
    assert!(cp_path.exists(), "checkpoint must persist after pause");
    assert!(!final_path.exists(), "final target must NOT exist while paused");

    throttle.store(false, Ordering::SeqCst);
    let resume = send_reply(&mut ws, 3, MessageBody::ResumeTask { task_id: task_id.clone() }).await;
    assert!(matches!(resume.body, MessageBody::Ack { ok: true, .. }));

    let (status, _, _) = wait_terminal(&mut ws, &task_id).await;
    assert_eq!(status, "completed");
    assert_eq!(std::fs::read(&final_path).unwrap(), payload);
    assert!(!part_path.exists(), ".admpart must be removed after atomic rename");
    assert!(!cp_path.exists(), "checkpoint must be removed after completion");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn conflict_policies_auto_rename_overwrite_skip_and_ask() {
    let dir = temp_test_dir("conflicts");
    let token = "cccc1111dddd2222eeee3333ffff4444";
    let payload: Vec<u8> = b"NEW_DOWNLOADED_PAYLOAD_DATA_1234567890".to_vec();
    let url = spawn_mock_range_server(Arc::new(payload.clone()), None).await;
    let (addr, _mgr) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    let comp_dir = dir.join("Compressed");
    std::fs::create_dir_all(&comp_dir).unwrap();
    let existing_path = comp_dir.join("report.zip");
    std::fs::write(&existing_path, b"OLD_CONTENT").unwrap();

    // 1. Default AutoRename -> "report (1).zip", then "report (2).zip"
    let tid1 = submit_file(&mut ws, 1, &url, "report.zip", None).await;
    let (st1, fname1, out1) = wait_terminal(&mut ws, &tid1).await;
    assert_eq!(st1, "completed");
    assert_eq!(fname1, "report (1).zip");
    assert_eq!(PathBuf::from(&out1), comp_dir.join("report (1).zip"));
    assert_eq!(std::fs::read(&existing_path).unwrap(), b"OLD_CONTENT");
    assert_eq!(std::fs::read(comp_dir.join("report (1).zip")).unwrap(), payload);

    let listed = send_reply(&mut ws, 2, MessageBody::ListTasks).await;
    let MessageBody::TaskList { tasks } = listed.body else {
        panic!("expected TaskList");
    };
    let t1 = tasks.iter().find(|t| t.task_id == tid1).unwrap();
    assert_eq!(t1.filename, "report (1).zip");
    assert_eq!(PathBuf::from(&t1.output_path), comp_dir.join("report (1).zip"));

    let tid2 = submit_file(&mut ws, 3, &url, "report.zip", Some(ConflictPolicy::AutoRename)).await;
    let (st2, fname2, _) = wait_terminal(&mut ws, &tid2).await;
    assert_eq!(st2, "completed");
    assert_eq!(fname2, "report (2).zip");
    assert_eq!(std::fs::read(comp_dir.join("report (2).zip")).unwrap(), payload);

    // 2. Overwrite replaces existing file in place
    let tid3 = submit_file(&mut ws, 4, &url, "report.zip", Some(ConflictPolicy::Overwrite)).await;
    let (st3, fname3, _) = wait_terminal(&mut ws, &tid3).await;
    assert_eq!(st3, "completed");
    assert_eq!(fname3, "report.zip");
    assert_eq!(std::fs::read(&existing_path).unwrap(), payload);
    assert!(!comp_dir.join("report.zip.admpart").exists());

    // 3. Skip via AppSettings keeps existing file untouched and removes .admpart
    let snap = send_reply(&mut ws, 5, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.conflict_policy = ConflictPolicy::Skip;
    let _ = send_reply(&mut ws, 6, MessageBody::UpdateSettings { settings }).await;

    let skip_path = comp_dir.join("skipme.zip");
    std::fs::write(&skip_path, b"KEEP_ME").unwrap();
    let tid4 = submit_file(&mut ws, 7, &url, "skipme.zip", None).await;
    let (st4, _, _) = wait_terminal(&mut ws, &tid4).await;
    assert_eq!(st4, "skipped");
    assert_eq!(std::fs::read(&skip_path).unwrap(), b"KEEP_ME");
    assert!(!comp_dir.join("skipme.zip.admpart").exists());

    // 4. Ask preserves both existing file and .admpart and marks status "conflict",
    //    then ResolveConflict completes the task with AutoRename without touching the original.
    let ask_path = comp_dir.join("askme.zip");
    std::fs::write(&ask_path, b"KEEP_ASK").unwrap();
    let tid5 = submit_file(&mut ws, 8, &url, "askme.zip", Some(ConflictPolicy::Ask)).await;
    let (st5, _, _) = wait_terminal(&mut ws, &tid5).await;
    assert_eq!(st5, "conflict");
    assert_eq!(std::fs::read(&ask_path).unwrap(), b"KEEP_ASK");
    assert!(comp_dir.join("askme.zip.admpart").exists());

    let res_ack = send_reply(
        &mut ws,
        9,
        MessageBody::ResolveConflict {
            task_id: tid5.clone(),
            policy: ConflictPolicy::AutoRename,
        },
    )
    .await;
    assert!(matches!(res_ack.body, MessageBody::Ack { ok: true, .. }));
    let (st5_res, fname5_res, _) = wait_terminal(&mut ws, &tid5).await;
    assert_eq!(st5_res, "completed");
    assert_eq!(fname5_res, "askme (1).zip");
    assert_eq!(std::fs::read(&ask_path).unwrap(), b"KEEP_ASK");
    assert_eq!(std::fs::read(comp_dir.join("askme (1).zip")).unwrap(), payload);

    let _ = std::fs::remove_dir_all(&dir);
}
