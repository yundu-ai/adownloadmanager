use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{ConflictPolicy, Envelope, MessageBody, OfferAction, MAIN_QUEUE_ID};
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use crate::common::{connect_ws, make_payload, send_req, temp_test_dir, wait_for_tasks_completed, WsClient};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn spawn_daemon_with_fake_platform(
    download_dir: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager, Arc<FakeOsPlatform>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let platform = Arc::new(FakeOsPlatform::new());
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        download_dir,
        token.to_string(),
        addr.port(),
        store,
        platform.clone(),
    )
    .unwrap();
    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });
    (addr, mgr, platform)
}

async fn spawn_disposition_range_server(payload: Arc<Vec<u8>>, disposition_name: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let disp = disposition_name.to_string();

    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let data = payload.clone();
            let disp = disp.clone();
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
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nContent-Disposition: attachment; filename=\"{disp}\"\r\nContent-Type: application/zip\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(slice).await;
                let _ = sock.shutdown().await;
            });
        }
    });

    format!("http://{addr}/download?id=42")
}

async fn wait_for_event<F, T>(ws: &mut WsClient, pred: F) -> T
where
    F: Fn(MessageBody) -> Option<T>,
{
    timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if env.reply_to.is_none() {
                if let Some(found) = pred(env.body) {
                    return found;
                }
            }
        }
        panic!("WS closed before expected event");
    })
    .await
    .expect("timed out waiting for expected broadcast event")
}

#[tokio::test]
async fn offer_download_probes_metadata_and_start_now_applies_user_overrides() {
    let dir = temp_test_dir("t06_start");
    let custom_dir = dir.join("CustomTarget");
    let token = "tok_t06_start";
    let (addr, _mgr, platform) = spawn_daemon_with_fake_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(6, 64 * 1024));
    let url = spawn_disposition_range_server(payload.clone(), "release-1.0.zip").await;

    let mut ext_ws = connect_ws(addr, token).await;
    let mut gui_ws = connect_ws(addr, token).await;

    // Send OfferDownload (silent mode is false by default; no GUI has identified yet -> triggers LaunchGui).
    let dec = send_req(
        &mut ext_ws,
        1,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: Some(77),
            url: url.clone(),
            final_url: None,
            filename: None,
            mime: None,
            file_size: None,
            referer: Some("https://downloads.example.com/page".into()),
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: None,
            post_body_b64: None,
            proxy_override: None,
            media_selection: None,
            remux_backend: None,
            ..Default::default()
        }),
    )
    .await;

    let offer_id = match dec.body {
        MessageBody::DownloadDecision {
            accepted: false,
            pending_confirmation: true,
            offer_id: Some(id),
            ..
        } => id,
        other => panic!("expected pending confirmation decision, got {other:?}"),
    };

    assert!(
        platform.actions().contains(&PlatformAction::LaunchGui),
        "daemon should wake GUI via OsPlatform::launch_gui when no adm-desktop client is connected"
    );

    let pending_offer = wait_for_event(&mut gui_ws, |b| match b {
        MessageBody::DownloadOfferPending { offer } if offer.offer_id == offer_id => Some(offer),
        _ => None,
    })
    .await;
    assert_eq!(pending_offer.filename, "release-1.0.zip");
    assert_eq!(pending_offer.file_size, Some(payload.len() as u64));
    assert_eq!(pending_offer.supports_range, Some(true));
    assert_eq!(pending_offer.category, "Compressed");
    assert_eq!(pending_offer.browser_download_id, Some(77));

    // User accepts with StartNow, renaming file and overriding save_dir + conflict policy.
    let ack = send_req(
        &mut gui_ws,
        2,
        MessageBody::RespondDownloadOffer {
            offer_id: offer_id.clone(),
            action: OfferAction::StartNow,
            filename: Some("renamed-pack.zip".into()),
            category: Some("Compressed".into()),
            save_dir: Some(custom_dir.display().to_string()),
            queue_id: Some(MAIN_QUEUE_ID.into()),
            conflict_policy: Some(ConflictPolicy::Overwrite),
            description: None,
            expected_checksum: None,
            open_publish_draft_on_complete: false,
        },
    )
    .await;
    assert!(matches!(ack.body, MessageBody::Ack { ok: true, .. }));

    // Extension receives DownloadOfferResolved(accepted=true) so it cancels the browser download.
    let task_id = wait_for_event(&mut ext_ws, |b| match b {
        MessageBody::DownloadOfferResolved {
            offer_id: oid,
            browser_download_id: Some(77),
            accepted: true,
            action: OfferAction::StartNow,
            task_id: Some(tid),
            ..
        } if oid == offer_id => Some(tid),
        _ => None,
    })
    .await;

    wait_for_tasks_completed(&mut gui_ws, std::slice::from_ref(&task_id), Duration::from_secs(10))
        .await;
    let saved = custom_dir.join("renamed-pack.zip");
    assert_eq!(std::fs::read(&saved).unwrap(), *payload);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn offer_download_later_persists_paused_task_and_cancels_browser_download() {
    let dir = temp_test_dir("t06_later");
    let token = "tok_t06_later";
    let (addr, _mgr, _platform) = spawn_daemon_with_fake_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(7, 32 * 1024));
    let url = spawn_disposition_range_server(payload.clone(), "later.zip").await;

    let mut ext_ws = connect_ws(addr, token).await;
    let mut gui_ws = connect_ws(addr, token).await;

    let dec = send_req(
        &mut ext_ws,
        1,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: Some(88),
            url,
            final_url: None,
            filename: None,
            mime: None,
            file_size: None,
            referer: None,
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: None,
            post_body_b64: None,
            proxy_override: None,
            media_selection: None,
            remux_backend: None,
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::DownloadDecision {
        offer_id: Some(offer_id),
        pending_confirmation: true,
        ..
    } = dec.body
    else {
        panic!("expected pending offer");
    };

    let _ = send_req(
        &mut gui_ws,
        2,
        MessageBody::RespondDownloadOffer {
            offer_id: offer_id.clone(),
            action: OfferAction::DownloadLater,
            filename: None,
            category: None,
            save_dir: None,
            queue_id: Some(MAIN_QUEUE_ID.into()),
            conflict_policy: None,
            description: None,
            expected_checksum: None,
            open_publish_draft_on_complete: false,
        },
    )
    .await;

    let task_id = wait_for_event(&mut ext_ws, |b| match b {
        MessageBody::DownloadOfferResolved {
            offer_id: oid,
            browser_download_id: Some(88),
            accepted: true,
            action: OfferAction::DownloadLater,
            task_id: Some(tid),
            ..
        } if oid == offer_id => Some(tid),
        _ => None,
    })
    .await;

    // Wait briefly and confirm task stays paused (not downloaded yet) with probed size recorded.
    sleep(Duration::from_millis(150)).await;
    let listed = send_req(&mut gui_ws, 3, MessageBody::ListTasks).await;
    let MessageBody::TaskList { tasks } = listed.body else {
        panic!("expected TaskList");
    };
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].task_id, task_id);
    assert_eq!(tasks[0].status, "paused");
    assert_eq!(tasks[0].total_bytes, Some(payload.len() as u64));

    // Resuming later completes the download cleanly.
    let _ = send_req(&mut gui_ws, 4, MessageBody::ResumeTask { task_id: task_id.clone() }).await;
    wait_for_tasks_completed(&mut gui_ws, &[task_id], Duration::from_secs(10)).await;
    assert_eq!(
        std::fs::read(dir.join("Compressed").join("later.zip")).unwrap(),
        *payload
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn offer_download_reject_returns_to_browser_without_persisting_task() {
    let dir = temp_test_dir("t06_reject");
    let token = "tok_t06_reject";
    let (addr, _mgr, _platform) = spawn_daemon_with_fake_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(8, 16 * 1024));
    let url = spawn_disposition_range_server(payload, "reject.pdf").await;

    let mut ext_ws = connect_ws(addr, token).await;
    let mut gui_ws = connect_ws(addr, token).await;

    let dec = send_req(
        &mut ext_ws,
        1,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: Some(99),
            url,
            final_url: None,
            filename: None,
            mime: None,
            file_size: None,
            referer: None,
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: None,
            post_body_b64: None,
            proxy_override: None,
            media_selection: None,
            remux_backend: None,
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::DownloadDecision {
        offer_id: Some(offer_id),
        pending_confirmation: true,
        ..
    } = dec.body
    else {
        panic!("expected pending offer");
    };

    // Pending offer is queryable via ListPendingOffers.
    let pending = send_req(&mut gui_ws, 2, MessageBody::ListPendingOffers).await;
    let MessageBody::PendingOffersList { offers } = pending.body else {
        panic!("expected PendingOffersList");
    };
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].offer_id, offer_id);

    // Rejecting notifies extension with accepted=false and leaves task list empty.
    let _ = send_req(
        &mut gui_ws,
        3,
        MessageBody::RespondDownloadOffer {
            offer_id: offer_id.clone(),
            action: OfferAction::Reject,
            filename: None,
            category: None,
            save_dir: None,
            queue_id: None,
            conflict_policy: None,
            description: None,
            expected_checksum: None,
            open_publish_draft_on_complete: false,
        },
    )
    .await;

    wait_for_event(&mut ext_ws, |b| match b {
        MessageBody::DownloadOfferResolved {
            offer_id: oid,
            browser_download_id: Some(99),
            accepted: false,
            action: OfferAction::Reject,
            task_id: None,
            ..
        } if oid == offer_id => Some(()),
        _ => None,
    })
    .await;

    let listed = send_req(&mut gui_ws, 4, MessageBody::ListTasks).await;
    let MessageBody::TaskList { tasks } = listed.body else {
        panic!("expected TaskList");
    };
    assert!(tasks.is_empty(), "rejected offer must not persist any task");

    let pending_after = send_req(&mut gui_ws, 5, MessageBody::ListPendingOffers).await;
    let MessageBody::PendingOffersList { offers } = pending_after.body else {
        panic!("expected PendingOffersList");
    };
    assert!(offers.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn silent_download_mode_skips_offer_dialog_and_starts_immediately() {
    let dir = temp_test_dir("t06_silent");
    let token = "tok_t06_silent";
    let (addr, _mgr, platform) = spawn_daemon_with_fake_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(7, 32 * 1024));
    let url = spawn_disposition_range_server(payload.clone(), "silent.zip").await;

    let mut ws = connect_ws(addr, token).await;
    let snap = send_req(&mut ws, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.silent_download_mode = true;
    let _ = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;

    let dec = send_req(
        &mut ws,
        3,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: Some(105),
            url,
            final_url: None,
            filename: Some("silent.zip".into()),
            mime: None,
            file_size: None,
            referer: None,
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: None,
            post_body_b64: None,
            proxy_override: None,
            media_selection: None,
            remux_backend: None,
            ..Default::default()
        }),
    )
    .await;

    let task_id = match dec.body {
        MessageBody::DownloadDecision {
            accepted: true,
            pending_confirmation: false,
            offer_id: None,
            task_id: Some(tid),
            ..
        } => tid,
        other => panic!("expected immediate accepted decision in silent mode, got {other:?}"),
    };

    assert!(
        !platform.actions().contains(&PlatformAction::LaunchGui),
        "silent mode should not pop up GUI confirmation dialog"
    );

    wait_for_tasks_completed(&mut ws, &[task_id], Duration::from_secs(10)).await;
    assert_eq!(
        std::fs::read(dir.join("Compressed").join("silent.zip")).unwrap(),
        *payload
    );

    let _ = std::fs::remove_dir_all(&dir);
}
