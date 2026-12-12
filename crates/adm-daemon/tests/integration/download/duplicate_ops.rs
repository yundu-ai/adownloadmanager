use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{
    ConflictPolicy, DuplicateUrlAction, DuplicateUrlPolicy, Envelope, MessageBody, OfferAction,
};
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use crate::common::{connect_ws, list_tasks, make_payload, send_req, temp_test_dir, WsClient};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn spawn_daemon(
    download_dir: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager, TaskStore, Arc<FakeOsPlatform>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (platform, store) = (Arc::new(FakeOsPlatform::new()), TaskStore::open_in_memory().unwrap());
    let mgr = DownloadManager::with_platform(download_dir, token.to_string(), addr.port(), store.clone(), platform.clone()).unwrap();
    let srv_mgr = mgr.clone();
    tokio::spawn(async move { let _ = run_ws_server_on_listener(listener, srv_mgr).await; });
    (addr, mgr, store, platform)
}

struct CountingRangeServer {
    base_url: String,
    probe_reqs: Arc<AtomicUsize>,
    body_reqs: Arc<AtomicUsize>,
    throttle: Arc<AtomicBool>,
}

async fn spawn_counting_server(payload: Arc<Vec<u8>>) -> CountingRangeServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (probe_reqs, body_reqs, throttle) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let (p_srv, b_srv, t_srv) = (probe_reqs.clone(), body_reqs.clone(), throttle.clone());
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (data, p_c, b_c, thr) = (payload.clone(), p_srv.clone(), b_srv.clone(), t_srv.clone());
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.lines().next().unwrap_or("").contains("missing") {
                    let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    return;
                }
                let range = req.lines().find_map(|line| {
                    let rest = line.strip_prefix("range: bytes=").or_else(|| line.strip_prefix("Range: bytes="))?;
                    let (s, e) = rest.trim().split_once('-')?;
                    let start = s.parse::<u64>().unwrap_or(0);
                    let end = if e.is_empty() { data.len() as u64 - 1 } else { e.parse::<u64>().unwrap_or(data.len() as u64 - 1) };
                    Some((start, end.min(data.len() as u64 - 1)))
                });
                let total = data.len() as u64;
                let (start, end, status) = match range {
                    Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                    None => (0, total - 1, "HTTP/1.1 200 OK"),
                };
                let slice = &data[start as usize..=end as usize];
                let is_probe = slice.len() == 1 && start == 0;
                if is_probe { p_c.fetch_add(1, Ordering::SeqCst); } else { b_c.fetch_add(1, Ordering::SeqCst); }
                let hdr = format!("{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"v2-02\"\r\nConnection: close\r\n\r\n", slice.len());
                if sock.write_all(hdr.as_bytes()).await.is_err() { return; }
                for chunk in slice.chunks(8 * 1024) {
                    if !is_probe && thr.load(Ordering::SeqCst) { sleep(Duration::from_millis(60)).await; }
                    if sock.write_all(chunk).await.is_err() { return; }
                }
                let _ = sock.shutdown().await;
            });
        }
    });
    CountingRangeServer { base_url: format!("http://{addr}"), probe_reqs, body_reqs, throttle }
}

fn dl_file(url: String, filename: Option<&str>, conflict_policy: Option<ConflictPolicy>) -> MessageBody {
    MessageBody::DownloadFile {
        url, filename: filename.map(str::to_string), headers: HashMap::new(),
        max_connections: Some(2), speed_limit_bps: None, conflict_policy,
        method: None, post_body_b64: None, expected_checksum: None, proxy_override: None,
        save_dir: None, queue_id: None, start_now: None, completion_action: None,
    }
}

async fn wait_status(ws: &mut WsClient, task_id: &str) -> (String, String, String) {
    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress { task_id: tid, filename, output_path, status, .. } = env.body {
                if tid == task_id && (status == "completed" || status == "skipped" || status == "conflict" || status.starts_with("failed")) {
                    return (status, filename, output_path);
                }
            }
        }
        panic!("WS closed before terminal state for {task_id}");
    }).await.expect("timed out waiting for terminal task progress")
}

async fn wait_event<F, T>(ws: &mut WsClient, pred: F) -> T
where F: Fn(MessageBody) -> Option<T> {
    timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if env.reply_to.is_none() {
                if let Some(v) = pred(env.body) { return v; }
            }
        }
        panic!("WS closed before expected broadcast event");
    }).await.expect("timed out waiting for broadcast event")
}

#[tokio::test]
async fn duplicate_url_ask_all_four_actions_and_offer_resolution() {
    let dir = temp_test_dir("v2_02_dup_ask");
    let token = "tok_v2_02_dup_ask";
    let (addr, _mgr, _store, platform) = spawn_daemon(dir.clone(), token).await;
    let payload = Arc::new(make_payload(21, 32 * 1024));
    let srv = spawn_counting_server(payload.clone()).await;

    let mut ws = connect_ws(addr, token).await;
    let mut obs = connect_ws(addr, token).await;
    let mut seq = 0u64;

    let orig_url = format!("{}/bundle.zip", srv.base_url);
    seq += 1;
    let dec = send_req(&mut ws, seq, dl_file(orig_url.clone(), Some("bundle.zip"), None)).await;
    let MessageBody::DownloadDecision { accepted: true, task_id: Some(orig_tid), .. } = dec.body else {
        panic!("expected initial download accepted, got {:?}", dec.body);
    };
    assert_eq!(wait_status(&mut ws, &orig_tid).await.0, "completed");
    let orig_path = dir.join("Compressed").join("bundle.zip");
    assert_eq!(std::fs::read(&orig_path).unwrap(), *payload);

    // 1. Duplicate URL with fragment/casing normalization -> Cancel leaves task count at 1
    let dup_url = format!("{}#section", orig_url.replace("http://", "HTTP://"));
    seq += 1;
    let dec_cancel = send_req(&mut ws, seq, dl_file(dup_url.clone(), Some("bundle.zip"), None)).await;
    let MessageBody::DownloadDecision { accepted: false, pending_confirmation: true, offer_id: Some(pid1), .. } = dec_cancel.body else {
        panic!("expected pending duplicate decision, got {:?}", dec_cancel.body);
    };
    let det1 = wait_event(&mut obs, |b| match b {
        MessageBody::DuplicateUrlDetected { pending_id, existing_task_id, existing_filename, suggested_filename, .. }
            if pending_id == pid1 => Some((existing_task_id, existing_filename, suggested_filename)),
        _ => None,
    }).await;
    assert_eq!(det1.0, orig_tid);
    assert_eq!(det1.1, "bundle.zip");
    assert_eq!(det1.2, "bundle (1).zip");

    seq += 1;
    let res1 = send_req(&mut ws, seq, MessageBody::ResolveDuplicateUrl { pending_id: pid1.clone(), action: DuplicateUrlAction::Cancel }).await;
    assert!(matches!(res1.body, MessageBody::DuplicateUrlResolved { ref pending_id, action: DuplicateUrlAction::Cancel, task_id: None } if pending_id == &pid1));
    assert_eq!(list_tasks(&mut ws, &mut seq).await.len(), 1);

    // 2. Duplicate via OfferDownload -> OpenExisting opens completed file & emits DownloadOfferResolved
    seq += 1;
    let dec_open = send_req(&mut ws, seq, MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
        browser_download_id: Some(501), url: orig_url.clone(), final_url: None, filename: Some("bundle.zip".into()),
        mime: None, file_size: None, referer: None, cookies: None, user_agent: None,
        headers: HashMap::new(), method: None, post_body_b64: None, proxy_override: None,
        media_selection: None, remux_backend: None,
            ..Default::default()
        })).await;
    let MessageBody::DownloadDecision { accepted: false, pending_confirmation: true, offer_id: Some(pid2), .. } = dec_open.body else {
        panic!("expected pending duplicate OfferDownload, got {:?}", dec_open.body);
    };
    seq += 1;
    let res2 = send_req(&mut ws, seq, MessageBody::ResolveDuplicateUrl { pending_id: pid2.clone(), action: DuplicateUrlAction::OpenExisting }).await;
    assert!(matches!(res2.body, MessageBody::DuplicateUrlResolved { action: DuplicateUrlAction::OpenExisting, task_id: Some(ref id), .. } if id == &orig_tid));
    let offer_resolved = wait_event(&mut obs, |b| match b {
        MessageBody::DownloadOfferResolved { offer_id, browser_download_id: Some(501), accepted: true, action: OfferAction::StartNow, task_id: Some(tid), .. }
            if offer_id == pid2 => Some(tid),
        _ => None,
    }).await;
    assert_eq!(offer_resolved, orig_tid);
    assert!(platform.actions().contains(&PlatformAction::OpenFile(orig_path.clone())));

    // 3. OverwriteExisting replaces corrupted file in place without creating a second task
    std::fs::write(&orig_path, b"CORRUPTED").unwrap();
    seq += 1;
    let MessageBody::DownloadDecision { offer_id: Some(pid3), .. } = send_req(&mut ws, seq, dl_file(orig_url.clone(), Some("bundle.zip"), None)).await.body else {
        panic!("expected pid3");
    };
    seq += 1;
    let res3 = send_req(&mut ws, seq, MessageBody::ResolveDuplicateUrl { pending_id: pid3, action: DuplicateUrlAction::OverwriteExisting }).await;
    assert!(matches!(res3.body, MessageBody::DuplicateUrlResolved { action: DuplicateUrlAction::OverwriteExisting, task_id: Some(ref id), .. } if id == &orig_tid));
    assert_eq!(wait_status(&mut ws, &orig_tid).await.0, "completed");
    assert_eq!(std::fs::read(&orig_path).unwrap(), *payload);
    assert_eq!(list_tasks(&mut ws, &mut seq).await.len(), 1);

    // 4. DownloadAsNew creates a new numbered task ("bundle (1).zip")
    seq += 1;
    let MessageBody::DownloadDecision { offer_id: Some(pid4), .. } = send_req(&mut ws, seq, dl_file(orig_url, Some("bundle.zip"), None)).await.body else {
        panic!("expected pid4");
    };
    seq += 1;
    let res4 = send_req(&mut ws, seq, MessageBody::ResolveDuplicateUrl { pending_id: pid4, action: DuplicateUrlAction::DownloadAsNew }).await;
    let MessageBody::DuplicateUrlResolved { action: DuplicateUrlAction::DownloadAsNew, task_id: Some(new_tid), .. } = res4.body else {
        panic!("expected DownloadAsNew task_id, got {:?}", res4.body);
    };
    assert_ne!(new_tid, orig_tid);
    let (st_new, fname_new, _) = wait_status(&mut ws, &new_tid).await;
    assert_eq!(st_new, "completed");
    assert_eq!(fname_new, "bundle (1).zip");
    assert_eq!(std::fs::read(dir.join("Compressed").join("bundle (1).zip")).unwrap(), *payload);
    assert_eq!(list_tasks(&mut ws, &mut seq).await.len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn duplicate_url_silent_and_non_ask_policies_execute_automatically() {
    let dir = temp_test_dir("v2_02_dup_auto");
    let token = "tok_v2_02_dup_auto";
    let (addr, _mgr, _store, platform) = spawn_daemon(dir.clone(), token).await;
    let payload = Arc::new(make_payload(22, 16 * 1024));
    let srv = spawn_counting_server(payload.clone()).await;

    let mut ws = connect_ws(addr, token).await;
    let mut seq = 0u64;
    let url = format!("{}/auto.zip", srv.base_url);

    seq += 1;
    let MessageBody::DownloadDecision { task_id: Some(tid0), .. } = send_req(&mut ws, seq, dl_file(url.clone(), Some("auto.zip"), None)).await.body else {
        panic!("expected initial task");
    };
    assert_eq!(wait_status(&mut ws, &tid0).await.0, "completed");

    let set_policy = async |ws: &mut WsClient, seq: &mut u64, silent: bool, policy: DuplicateUrlPolicy| {
        *seq += 1;
        let MessageBody::SettingsSnapshot { mut settings, .. } = send_req(ws, *seq, MessageBody::GetSettings).await.body else { panic!() };
        settings.silent_download_mode = silent;
        settings.duplicate_url_policy = policy;
        *seq += 1;
        let _ = send_req(ws, *seq, MessageBody::UpdateSettings { settings }).await;
    };

    // Skip policy -> rejected without creating duplicate
    set_policy(&mut ws, &mut seq, true, DuplicateUrlPolicy::Skip).await;
    seq += 1;
    let skip_dec = send_req(&mut ws, seq, dl_file(url.clone(), Some("auto.zip"), None)).await;
    assert!(matches!(skip_dec.body, MessageBody::DownloadDecision { accepted: false, task_id: None, pending_confirmation: false, .. }));
    assert_eq!(list_tasks(&mut ws, &mut seq).await.len(), 1);

    // OpenExisting policy -> opens existing file via OsPlatform
    set_policy(&mut ws, &mut seq, false, DuplicateUrlPolicy::OpenExisting).await;
    seq += 1;
    let open_dec = send_req(&mut ws, seq, dl_file(url.clone(), Some("auto.zip"), None)).await;
    assert!(matches!(open_dec.body, MessageBody::DownloadDecision { accepted: true, task_id: Some(ref id), .. } if id == &tid0));
    assert!(platform.actions().contains(&PlatformAction::OpenFile(dir.join("Compressed").join("auto.zip"))));

    // AutoRename policy -> spawns numbered copy automatically
    set_policy(&mut ws, &mut seq, true, DuplicateUrlPolicy::AutoRename).await;
    seq += 1;
    let MessageBody::DownloadDecision { accepted: true, task_id: Some(tid1), .. } = send_req(&mut ws, seq, dl_file(url, Some("auto.zip"), None)).await.body else {
        panic!("expected auto-renamed duplicate");
    };
    let (st1, fn1, _) = wait_status(&mut ws, &tid1).await;
    assert_eq!(st1, "completed");
    assert_eq!(fn1, "auto (1).zip");
    assert_eq!(std::fs::read(dir.join("Compressed").join("auto (1).zip")).unwrap(), *payload);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn pre_download_conflict_precheck_issues_zero_body_requests_and_resumes_cleanly() {
    let dir = temp_test_dir("v2_02_precheck");
    let token = "tok_v2_02_precheck";
    let (addr, _mgr, _store, _platform) = spawn_daemon(dir.clone(), token).await;
    let payload = Arc::new(make_payload(23, 64 * 1024));
    let srv = spawn_counting_server(payload.clone()).await;

    let mut ws = connect_ws(addr, token).await;
    let mut seq = 0u64;
    let comp_dir = dir.join("Compressed");
    std::fs::create_dir_all(&comp_dir).unwrap();

    // 1. Skip: existing file -> status "skipped" with ZERO body GET requests
    let skip_file = comp_dir.join("pre_skip.zip");
    std::fs::write(&skip_file, b"KEEP_SKIP").unwrap();
    seq += 1;
    let MessageBody::DownloadDecision { task_id: Some(tid_skip), .. } = send_req(
        &mut ws, seq, dl_file(format!("{}/s.zip", srv.base_url), Some("pre_skip.zip"), Some(ConflictPolicy::Skip))
    ).await.body else { panic!() };
    assert_eq!(wait_status(&mut ws, &tid_skip).await.0, "skipped");
    assert_eq!(srv.body_reqs.load(Ordering::SeqCst), 0, "Skip must issue 0 body GETs");
    assert!(srv.probe_reqs.load(Ordering::SeqCst) >= 1);
    assert_eq!(std::fs::read(&skip_file).unwrap(), b"KEEP_SKIP");

    // 2. Ask: existing file -> status "conflict" with ZERO body GET requests & no .admpart
    let ask_file = comp_dir.join("pre_ask.zip");
    std::fs::write(&ask_file, b"KEEP_ASK").unwrap();
    seq += 1;
    let MessageBody::DownloadDecision { task_id: Some(tid_ask), .. } = send_req(
        &mut ws, seq, dl_file(format!("{}/a.zip", srv.base_url), Some("pre_ask.zip"), Some(ConflictPolicy::Ask))
    ).await.body else { panic!() };
    assert_eq!(wait_status(&mut ws, &tid_ask).await.0, "conflict");
    assert_eq!(srv.body_reqs.load(Ordering::SeqCst), 0, "Ask must issue 0 body GETs");
    assert!(!comp_dir.join("pre_ask.zip.admpart").exists());

    // ResolveConflict(AutoRename) -> downloads body & completes into "pre_ask (1).zip"
    seq += 1;
    let ack = send_req(&mut ws, seq, MessageBody::ResolveConflict { task_id: tid_ask.clone(), policy: ConflictPolicy::AutoRename }).await;
    assert!(matches!(ack.body, MessageBody::Ack { ok: true, .. }));
    let (st_res, fn_res, _) = wait_status(&mut ws, &tid_ask).await;
    assert_eq!(st_res, "completed");
    assert_eq!(fn_res, "pre_ask (1).zip");
    assert!(srv.body_reqs.load(Ordering::SeqCst) >= 1);
    assert_eq!(std::fs::read(&ask_file).unwrap(), b"KEEP_ASK");
    assert_eq!(std::fs::read(comp_dir.join("pre_ask (1).zip")).unwrap(), *payload);

    // 3. Ask -> ResolveConflict(Skip) marks skipped with zero additional body requests
    let body_before_skip = srv.body_reqs.load(Ordering::SeqCst);
    seq += 1;
    let MessageBody::DownloadDecision { task_id: Some(tid_ask_skip), .. } = send_req(
        &mut ws, seq, dl_file(format!("{}/a2.zip", srv.base_url), Some("pre_ask.zip"), Some(ConflictPolicy::Ask))
    ).await.body else { panic!() };
    assert_eq!(wait_status(&mut ws, &tid_ask_skip).await.0, "conflict");
    seq += 1;
    let ack_skip = send_req(&mut ws, seq, MessageBody::ResolveConflict { task_id: tid_ask_skip.clone(), policy: ConflictPolicy::Skip }).await;
    assert!(matches!(ack_skip.body, MessageBody::Ack { ok: true, .. }));
    assert_eq!(wait_status(&mut ws, &tid_ask_skip).await.0, "skipped");
    assert_eq!(srv.body_reqs.load(Ordering::SeqCst), body_before_skip);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn clear_completed_batch_relocate_properties_headers_and_clipboard_import() {
    let dir = temp_test_dir("v2_02_task_ops");
    let moved_dir = temp_test_dir("v2_02_moved");
    let prop_dir = temp_test_dir("v2_02_prop_dir");
    let token = "tok_v2_02_task_ops";
    let (addr, _mgr, store, _platform) = spawn_daemon(dir.clone(), token).await;
    let payload = Arc::new(make_payload(24, 192 * 1024));
    let srv = spawn_counting_server(payload.clone()).await;

    let mut ws = connect_ws(addr, token).await;
    let mut seq = 0u64;

    // 1. Create completed task with sensitive + non-sensitive headers -> verify TaskStatusDto.headers & incremental edit
    seq += 1;
    let MessageBody::DownloadDecision { task_id: Some(tid_done), .. } = send_req(
        &mut ws, seq, MessageBody::DownloadFile {
            url: format!("{}/done.zip", srv.base_url),
            filename: Some("done.zip".into()),
            headers: HashMap::from([
                ("Authorization".into(), "Bearer top-secret".into()),
                ("Cookie".into(), "sid=hidden".into()),
                ("X-Custom".into(), "v1".into()),
                ("Accept-Language".into(), "zh-CN".into()),
            ]),
            max_connections: Some(2), speed_limit_bps: None, conflict_policy: None,
            method: None, post_body_b64: None, expected_checksum: None, proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    ).await.body else { panic!() };
    assert_eq!(wait_status(&mut ws, &tid_done).await.0, "completed");

    let tasks = list_tasks(&mut ws, &mut seq).await;
    let t_done = tasks.iter().find(|t| t.task_id == tid_done).unwrap();
    assert_eq!(t_done.headers.get("X-Custom").map(String::as_str), Some("v1"));
    assert_eq!(t_done.headers.get("Accept-Language").map(String::as_str), Some("zh-CN"));
    assert!(!t_done.headers.contains_key("Authorization"));
    assert!(!t_done.headers.contains_key("Cookie"));

    // UpdateTaskProperties: change save_dir + incrementally edit non-sensitive headers (secrets preserved!)
    seq += 1;
    let upd = send_req(&mut ws, seq, MessageBody::UpdateTaskProperties {
        task_id: tid_done.clone(), url: None, filename: None,
        save_dir: Some(prop_dir.display().to_string()),
        referer: None, description: None,
        headers: Some(HashMap::from([
            ("X-Custom".into(), "v2".into()),
            ("X-Added".into(), "ok".into()),
        ])),
        speed_limit_bps: None, expected_checksum: None,
        force_sync_without_validator: None,
        ignore_quota: None,
    }).await;
    assert!(matches!(upd.body, MessageBody::Ack { ok: true, .. }));
    let moved_prop_file = prop_dir.join("done.zip");
    assert_eq!(std::fs::read(&moved_prop_file).unwrap(), *payload);
    let persisted = store.get_task(&tid_done).unwrap().unwrap();
    assert_eq!(persisted.headers.get("Authorization").map(String::as_str), Some("Bearer top-secret"));
    assert_eq!(persisted.headers.get("Cookie").map(String::as_str), Some("sid=hidden"));
    assert_eq!(persisted.headers.get("X-Custom").map(String::as_str), Some("v2"));
    assert_eq!(persisted.headers.get("X-Added").map(String::as_str), Some("ok"));
    assert!(!persisted.headers.contains_key("Accept-Language"));

    // 2. Create a paused task (with .admpart + checkpoint) & a failed task
    srv.throttle.store(true, Ordering::SeqCst);
    seq += 1;
    let MessageBody::DownloadDecision { task_id: Some(tid_paused), .. } = send_req(
        &mut ws, seq, dl_file(format!("{}/paused.zip", srv.base_url), Some("paused.zip"), None)
    ).await.body else { panic!() };
    timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress { task_id, downloaded_bytes, status, .. } = env.body {
                if task_id == tid_paused && status == "downloading" && downloaded_bytes > 0 { break; }
            }
        }
    }).await.unwrap();
    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::CancelTask { task_id: tid_paused.clone() }).await;
    sleep(Duration::from_millis(200)).await;
    srv.throttle.store(false, Ordering::SeqCst);

    seq += 1;
    let MessageBody::DownloadDecision { task_id: Some(tid_fail), .. } = send_req(
        &mut ws, seq, dl_file(format!("{}/missing.bin", srv.base_url), Some("missing.bin"), None)
    ).await.body else { panic!() };
    assert!(wait_status(&mut ws, &tid_fail).await.0.starts_with("failed"));

    // 3. BatchChangeSaveDir moves BOTH completed file AND paused task (.admpart + .adm.json)
    seq += 1;
    let bmv = send_req(&mut ws, seq, MessageBody::BatchChangeSaveDir {
        task_ids: vec![tid_done.clone(), tid_paused.clone()],
        target_dir: moved_dir.display().to_string(),
    }).await;
    assert!(matches!(bmv.body, MessageBody::Ack { ok: true, .. }));
    assert_eq!(std::fs::read(moved_dir.join("done.zip")).unwrap(), *payload);
    assert!(!moved_prop_file.exists());
    assert!(moved_dir.join("paused.zip.admpart").exists());
    assert!(moved_dir.join("paused.zip.admpart.adm.json").exists());

    // 4. ClearCompletedTasks removes ONLY completed/skipped, preserving paused & failed AND disk file
    seq += 1;
    let clr = send_req(&mut ws, seq, MessageBody::ClearCompletedTasks { delete_files: false }).await;
    assert!(matches!(clr.body, MessageBody::Ack { ok: true, .. }));
    let remaining = list_tasks(&mut ws, &mut seq).await;
    assert!(!remaining.iter().any(|t| t.task_id == tid_done), "completed task must be cleared");
    assert!(remaining.iter().any(|t| t.task_id == tid_paused), "paused task must be preserved");
    assert!(remaining.iter().any(|t| t.task_id == tid_fail), "failed task must be preserved");
    assert!(moved_dir.join("done.zip").exists(), "delete_files=false must keep local file");

    // Resuming relocated paused task completes cleanly in moved_dir!
    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::ResumeTask { task_id: tid_paused.clone() }).await;
    assert_eq!(wait_status(&mut ws, &tid_paused).await.0, "completed");
    assert_eq!(std::fs::read(moved_dir.join("paused.zip")).unwrap(), *payload);

    // 5. BatchImportClipboard parses multi-URL clipboard text and enqueues into target custom queue
    seq += 1;
    let MessageBody::QueueList { queues } = send_req(&mut ws, seq, MessageBody::CreateQueue { name: "ClipboardQ".into(), max_concurrent: Some(2), queue_type: adm_ipc::QueueType::Download, sync_interval_mins: None }).await.body else { panic!() };
    let clip_qid = queues.iter().find(|q| q.name == "ClipboardQ").unwrap().queue_id.clone();

    let clip_text = format!(
        "Links:\n[one]({0}/clip1.zip),\n{0}/clip2.zip!\nDuplicate: {0}/clip1.zip#frag\n",
        srv.base_url
    );
    seq += 1;
    let imp = send_req(&mut ws, seq, MessageBody::BatchImportClipboard {
        text: clip_text,
        queue_id: Some(clip_qid.clone()),
        category: Some("Compressed".into()),
        start_now: false,
    }).await;
    let MessageBody::BatchDownloadResult { accepted_count, task_ids } = imp.body else {
        panic!("expected BatchDownloadResult, got {:?}", imp.body);
    };
    assert_eq!(accepted_count, 2);
    assert_eq!(task_ids.len(), 2);
    let after_imp = list_tasks(&mut ws, &mut seq).await;
    for tid in &task_ids {
        let t = after_imp.iter().find(|t| &t.task_id == tid).unwrap();
        assert_eq!(t.queue_id, clip_qid);
        assert_eq!(t.category, "Compressed");
        assert_eq!(t.status, "paused", "start_now=false must enqueue tasks paused");
    }

    // BatchImportClipboard with start_now=true downloads immediately into the queue
    seq += 1;
    let MessageBody::BatchDownloadResult { accepted_count: ac2, task_ids: tids2 } = send_req(&mut ws, seq, MessageBody::BatchImportClipboard {
        text: format!("Direct link: {}/clip_now.zip", srv.base_url),
        queue_id: Some(clip_qid), category: Some("Compressed".into()), start_now: true,
    }).await.body else { panic!("expected BatchDownloadResult") };
    assert_eq!(ac2, 1);
    assert_eq!(wait_status(&mut ws, &tids2[0]).await.0, "completed");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&moved_dir);
    let _ = std::fs::remove_dir_all(&prop_dir);
}
