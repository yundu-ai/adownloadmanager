use adm_ipc::{CategoryRule, Envelope, MessageBody, OfferAction, RemuxBackendPreference};
use adm_store::TaskStore;
use crate::common::{
    connect_ws, make_fmp4_init, make_fmp4_seg, make_payload, send_req, spawn_daemon_with_store,
    spawn_test_daemon, temp_test_dir, ThrottledServer, WsClient,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn submit_file(ws: &mut WsClient, seq: u64, url: &str, filename: &str) -> String {
    let reply = send_req(
        ws,
        seq,
        MessageBody::DownloadFile {
            url: url.to_string(),
            filename: Some(filename.to_string()),
            headers: HashMap::new(),
            max_connections: Some(2),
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
    match reply.body {
        MessageBody::DownloadDecision {
            accepted: true,
            task_id: Some(id),
            ..
        } => id,
        other => panic!("expected accepted DownloadDecision, got {other:?}"),
    }
}

async fn offer_and_get_pending(
    ws: &mut WsClient,
    seq: u64,
    url: &str,
    filename: &str,
) -> adm_ipc::DownloadOfferDto {
    let dec = send_req(
        ws,
        seq,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: Some(seq as i64),
            url: url.to_string(),
            final_url: None,
            filename: Some(filename.to_string()),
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
        pending_confirmation: true,
        offer_id: Some(oid),
        ..
    } = dec.body
    else {
        panic!("expected pending OfferDownload, got {:?}", dec.body);
    };
    let listed = send_req(ws, seq + 10_000, MessageBody::ListPendingOffers).await;
    let MessageBody::PendingOffersList { offers } = listed.body else {
        panic!("expected PendingOffersList, got {:?}", listed.body);
    };
    offers.into_iter().find(|o| o.offer_id == oid).expect("pending offer missing")
}

async fn accept_offer(
    ws: &mut WsClient,
    seq: u64,
    offer_id: &str,
    action: OfferAction,
    save_dir: Option<String>,
) -> String {
    let ack = send_req(
        ws,
        seq,
        MessageBody::RespondDownloadOffer {
            offer_id: offer_id.to_string(),
            action,
            filename: None,
            category: None,
            save_dir,
            queue_id: None,
            conflict_policy: None,
            description: None,
            expected_checksum: None,
            open_publish_draft_on_complete: false,
        },
    )
    .await;
    assert!(matches!(ack.body, MessageBody::Ack { ok: true, .. }));
    timeout(Duration::from_secs(5), async {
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
    .expect("timed out waiting for DownloadOfferResolved")
}

async fn wait_terminal(ws: &mut WsClient, task_id: &str) -> (String, String, String) {
    timeout(Duration::from_secs(12), async {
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
                    && (status.starts_with("completed")
                        || status == "skipped"
                        || status == "conflict"
                        || status.starts_with("failed"))
                {
                    return (status.clone(), filename.clone(), output_path.clone());
                }
            }
        }
        panic!("WS closed before terminal state for {task_id}");
    })
    .await
    .expect("timed out waiting for terminal task state")
}

async fn wait_downloading_bytes(ws: &mut WsClient, task_id: &str) {
    timeout(Duration::from_secs(6), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: ref tid,
                downloaded_bytes,
                ref status,
                ..
            } = env.body
            {
                if tid == task_id && status == "downloading" && downloaded_bytes > 0 {
                    return;
                }
            }
        }
        panic!("WS closed before active download progress");
    })
    .await
    .expect("timed out waiting for downloading progress");
}

fn dir_entries(dir: &Path) -> Vec<String> {
    if !dir.exists() {
        return vec![];
    }
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect()
}

fn files_map(names: &[&str], payload: &[u8]) -> HashMap<String, Vec<u8>> {
    names.iter().map(|n| ((*n).to_string(), payload.to_vec())).collect()
}

async fn spawn_gated_hls_server(gate_open: Arc<AtomicBool>) -> String {
    let init = make_fmp4_init(1);
    let m3u8 = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:4\n#EXT-X-MAP:URI=\"/init.mp4\"\n#EXTINF:4.0,\n/s1.m4s\n#EXTINF:4.0,\n/s2.m4s\n#EXTINF:4.0,\n/s3.m4s\n#EXTINF:4.0,\n/s4.m4s\n#EXT-X-ENDLIST\n";
    let mut routes: HashMap<String, Vec<u8>> = HashMap::new();
    routes.insert("/master.m3u8".into(), m3u8.as_bytes().to_vec());
    routes.insert("/init.mp4".into(), init);
    for i in 1..=4u32 {
        routes.insert(format!("/s{i}.m4s"), make_fmp4_seg(1, i, i as u8, 8 * 1024));
    }
    let routes = Arc::new(routes);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (routes, gate) = (routes.clone(), gate_open.clone());
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
                if path == "/s3.m4s" || path == "/s4.m4s" {
                    while !gate.load(Ordering::SeqCst) {
                        sleep(Duration::from_millis(25)).await;
                    }
                }
                if let Some(body) = routes.get(path) {
                    let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(body).await;
                } else {
                    let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });
    format!("http://{addr}/master.m3u8")
}

#[tokio::test]
async fn source_domain_category_overrides_extension_and_media_categories() {
    let dir = temp_test_dir("v2_03_domain");
    let token = "3333aaaa1111bbbb2222cccc4444dddd";
    let payload = make_payload(7, 32 * 1024);
    let server = ThrottledServer::spawn(files_map(&["bundle.zip", "manual.pdf"], &payload), 0).await;
    server.release();
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    // Domain-only category with higher sort_order (500 > Video's 10) must still override Video & media fallback.
    let _ = send_req(&mut ws, 1, MessageBody::UpsertCategory {
        category: CategoryRule {
            id: "youtube".into(), name: "YouTube".into(), extensions: vec![],
            domain_patterns: vec!["*.GoogleVideo.com".into()], save_dir: "YouTubeClips".into(), sort_order: 500,
        },
    }).await;

    // Domain + extensions category overriding Compressed ONLY for .zip from 127.0.0.1.
    let res = send_req(&mut ws, 2, MessageBody::UpsertCategory {
        category: CategoryRule {
            id: "local_zips".into(), name: "LocalZips".into(), extensions: vec!["zip".into()],
            domain_patterns: vec!["127.0.0.1".into()], save_dir: "LocalZips".into(), sort_order: 200,
        },
    }).await;
    let MessageBody::CategoryList { categories } = res.body else { panic!("expected CategoryList") };
    assert_eq!(categories.iter().find(|c| c.id == "youtube").unwrap().domain_patterns, vec!["*.googlevideo.com"]);

    let yt_mp4 = offer_and_get_pending(&mut ws, 3, "https://rr1---sn.googlevideo.com/videoplayback.mp4", "clip.mp4").await;
    assert_eq!(yt_mp4.category, "YouTube");
    assert_eq!(PathBuf::from(&yt_mp4.save_dir), dir.join("YouTubeClips"));

    let yt_hls = offer_and_get_pending(&mut ws, 4, "https://rr2.googlevideo.com/stream/master.m3u8", "live.m3u8").await;
    assert_eq!(yt_hls.category, "YouTube");
    assert_eq!(PathBuf::from(&yt_hls.save_dir), dir.join("YouTubeClips"));

    let other_mp4 = offer_and_get_pending(&mut ws, 5, "https://cdn.example.org/movie.mp4", "movie.mp4").await;
    assert_eq!(other_mp4.category, "Video");

    let tid_zip = submit_file(&mut ws, 6, &server.url("bundle.zip"), "bundle.zip").await;
    let (st_zip, _, out_zip) = wait_terminal(&mut ws, &tid_zip).await;
    assert_eq!(st_zip, "completed");
    assert_eq!(PathBuf::from(&out_zip), dir.join("LocalZips").join("bundle.zip"));
    assert_eq!(std::fs::read(&out_zip).unwrap(), payload);

    let tid_pdf = submit_file(&mut ws, 7, &server.url("manual.pdf"), "manual.pdf").await;
    let (st_pdf, _, out_pdf) = wait_terminal(&mut ws, &tid_pdf).await;
    assert_eq!(st_pdf, "completed");
    assert_eq!(PathBuf::from(&out_pdf), dir.join("Documents").join("manual.pdf"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn remember_last_category_dir_false_vs_true_on_offer_accept() {
    let dir = temp_test_dir("v2_03_remember");
    let custom_1 = temp_test_dir("v2_03_rem_c1");
    let custom_2 = temp_test_dir("v2_03_rem_c2");
    let custom_3 = temp_test_dir("v2_03_rem_c3");
    let token = "4444aaaa1111bbbb2222cccc5555dddd";
    let payload = make_payload(19, 16 * 1024);
    let server = ThrottledServer::spawn(files_map(&["alpha.zip", "beta.zip", "gamma.zip"], &payload), 0).await;
    server.release();
    let (addr, _mgr, store) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;
    let mut ws_obs = connect_ws(addr, token).await;

    let snap = send_req(&mut ws, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else { panic!("expected SettingsSnapshot") };
    assert!(!settings.remember_last_category_dir);

    // remember_last_category_dir == false: single-task override does NOT mutate Compressed default.
    let o1 = offer_and_get_pending(&mut ws, 2, &server.url("alpha.zip"), "alpha.zip").await;
    assert_eq!(PathBuf::from(&o1.save_dir), dir.join("Compressed"));
    let tid1 = accept_offer(&mut ws, 3, &o1.offer_id, OfferAction::StartNow, Some(custom_1.display().to_string())).await;
    let (st1, _, out1) = wait_terminal(&mut ws, &tid1).await;
    assert_eq!(st1, "completed");
    assert_eq!(PathBuf::from(&out1), custom_1.join("alpha.zip"));

    let o2 = offer_and_get_pending(&mut ws, 4, &server.url("beta.zip"), "beta.zip").await;
    assert_eq!(PathBuf::from(&o2.save_dir), dir.join("Compressed"));

    // Enable remember_last_category_dir = true -> StartNow updates Compressed + broadcasts CategoryList.
    settings.remember_last_category_dir = true;
    let _ = send_req(&mut ws, 5, MessageBody::UpdateSettings { settings }).await;

    let tid2 = accept_offer(&mut ws, 6, &o2.offer_id, OfferAction::StartNow, Some(custom_2.display().to_string())).await;
    let (st2, _, out2) = wait_terminal(&mut ws, &tid2).await;
    assert_eq!(st2, "completed");
    assert_eq!(PathBuf::from(&out2), custom_2.join("beta.zip"));

    let broadcasted = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws_obs.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::CategoryList { categories } = env.body {
                if let Some(c) = categories.into_iter().find(|c| c.id == "compressed") {
                    if PathBuf::from(&c.save_dir) == custom_2 {
                        return c.save_dir;
                    }
                }
            }
        }
        panic!("WS closed before CategoryList broadcast");
    }).await.expect("expected CategoryList broadcast");
    assert_eq!(PathBuf::from(broadcasted), custom_2);

    // Subsequent offer proposes custom_2, and DownloadLater with custom_3 persists custom_3.
    let o3 = offer_and_get_pending(&mut ws, 7, &server.url("gamma.zip"), "gamma.zip").await;
    assert_eq!(PathBuf::from(&o3.save_dir), custom_2);
    let _ = accept_offer(&mut ws, 8, &o3.offer_id, OfferAction::DownloadLater, Some(custom_3.display().to_string())).await;

    let comp = store.list_categories().unwrap().into_iter().find(|c| c.id == "compressed").unwrap();
    assert_eq!(PathBuf::from(&comp.save_dir), custom_3);

    for d in [dir, custom_1, custom_2, custom_3] { let _ = std::fs::remove_dir_all(d); }
}

#[tokio::test]
async fn independent_temp_dir_isolates_admpart_resumes_across_restart_relocates_and_cleans_up() {
    let dir = temp_test_dir("v2_03_tmp_target");
    let temp_dir = temp_test_dir("v2_03_tmp_staging");
    let relocated_dir = temp_test_dir("v2_03_tmp_reloc");
    let db_dir = temp_test_dir("v2_03_tmp_db");
    let db_path = db_dir.join("adm.db");
    let token = "5555aaaa1111bbbb2222cccc6666dddd";

    let payload = make_payload(31, 128 * 1024);
    let srv_main = ThrottledServer::spawn(files_map(&["movie.mp4"], &payload), 0).await;
    let store1 = TaskStore::open(&db_path).unwrap();
    let (addr1, _mgr1) = spawn_daemon_with_store(dir.clone(), store1, token).await;
    let mut ws1 = connect_ws(addr1, token).await;

    let snap = send_req(&mut ws1, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else { panic!("expected SettingsSnapshot") };
    settings.temp_download_dir = temp_dir.display().to_string();
    let _ = send_req(&mut ws1, 2, MessageBody::UpdateSettings { settings }).await;

    // 1. Download into temp_dir, pause mid-flight, verify target dir untouched while temp_dir holds .admpart + .adm.json.
    let tid = submit_file(&mut ws1, 3, &srv_main.url("movie.mp4"), "movie.mp4").await;
    wait_downloading_bytes(&mut ws1, &tid).await;

    let video_dir = dir.join("Video");
    let expected_part = adm_core::part_path_in_temp(&video_dir.join("movie.mp4"), Some(&temp_dir));
    let expected_cp = adm_core::checkpoint_path_for_part(&expected_part);
    assert!(dir_entries(&video_dir).is_empty(), "target dir must be untouched during download");
    assert!(expected_part.exists(), ".admpart must exist inside temp_dir");

    let _ = send_req(&mut ws1, 4, MessageBody::CancelTask { task_id: tid.clone() }).await;
    sleep(Duration::from_millis(250)).await;
    assert!(expected_part.exists() && expected_cp.exists());
    assert!(dir_entries(&video_dir).is_empty());

    // 2. Restart daemon on same SQLite DB, release server, resume from temp_dir & finalize cleanly!
    drop(ws1);
    drop(_mgr1);
    srv_main.release();

    let (addr2, _mgr2) = spawn_daemon_with_store(dir.clone(), TaskStore::open(&db_path).unwrap(), token).await;
    let mut ws2 = connect_ws(addr2, token).await;
    let res = send_req(&mut ws2, 10, MessageBody::ResumeTask { task_id: tid.clone() }).await;
    assert!(matches!(res.body, MessageBody::Ack { ok: true, .. }));
    let (st, _, out) = wait_terminal(&mut ws2, &tid).await;
    assert_eq!(st, "completed");
    assert_eq!(PathBuf::from(&out), video_dir.join("movie.mp4"));
    assert_eq!(std::fs::read(&out).unwrap(), payload);
    assert!(dir_entries(&temp_dir).is_empty(), "temp_dir must be clean after finalize");

    // 3. Relocate paused task with temp_download_dir -> temp files re-keyed and resumed to relocated_dir!
    let srv_reloc = ThrottledServer::spawn(files_map(&["move.zip"], &payload), 0).await;
    let tid_reloc = submit_file(&mut ws2, 11, &srv_reloc.url("move.zip"), "move.zip").await;
    wait_downloading_bytes(&mut ws2, &tid_reloc).await;
    let _ = send_req(&mut ws2, 12, MessageBody::CancelTask { task_id: tid_reloc.clone() }).await;
    sleep(Duration::from_millis(250)).await;

    let moved = send_req(&mut ws2, 13, MessageBody::BatchChangeSaveDir {
        task_ids: vec![tid_reloc.clone()], target_dir: relocated_dir.display().to_string(),
    }).await;
    assert!(matches!(moved.body, MessageBody::Ack { ok: true, .. }));
    assert!(adm_core::part_path_in_temp(&relocated_dir.join("move.zip"), Some(&temp_dir)).exists());

    srv_reloc.release();
    let _ = send_req(&mut ws2, 14, MessageBody::ResumeTask { task_id: tid_reloc.clone() }).await;
    let (st_r, _, out_r) = wait_terminal(&mut ws2, &tid_reloc).await;
    assert_eq!(st_r, "completed");
    assert_eq!(PathBuf::from(&out_r), relocated_dir.join("move.zip"));
    assert_eq!(std::fs::read(&out_r).unwrap(), payload);
    assert!(dir_entries(&temp_dir).is_empty());

    // 4. Delete paused task cleans up its .admpart & .adm.json inside temp_dir.
    let srv_del = ThrottledServer::spawn(files_map(&["gone.zip"], &payload), 0).await;
    let tid_del = submit_file(&mut ws2, 15, &srv_del.url("gone.zip"), "gone.zip").await;
    wait_downloading_bytes(&mut ws2, &tid_del).await;
    let _ = send_req(&mut ws2, 16, MessageBody::CancelTask { task_id: tid_del.clone() }).await;
    sleep(Duration::from_millis(200)).await;
    assert!(!dir_entries(&temp_dir).is_empty());

    let _ = send_req(&mut ws2, 17, MessageBody::DeleteTask { task_id: tid_del, delete_file: false }).await;
    assert!(dir_entries(&temp_dir).is_empty(), "DeleteTask must clean temp_dir artifacts");

    for d in [dir, temp_dir, relocated_dir, db_dir] { let _ = std::fs::remove_dir_all(d); }
}

#[tokio::test]
async fn independent_temp_dir_isolates_media_fragments_resumes_and_finalizes() {
    let dir = temp_test_dir("v2_03_media_target");
    let temp_dir = temp_test_dir("v2_03_media_staging");
    let token = "6666aaaa1111bbbb2222cccc7777dddd";

    let gate = Arc::new(AtomicBool::new(false));
    let m3u8_url = spawn_gated_hls_server(gate.clone()).await;
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    let snap = send_req(&mut ws, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else { panic!("expected SettingsSnapshot") };
    settings.temp_download_dir = temp_dir.display().to_string();
    let _ = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;

    let dec = send_req(&mut ws, 3, MessageBody::DownloadMedia {
        manifest_url: m3u8_url, filename: Some("clip.mp4".into()), headers: HashMap::new(),
        remux_backend: RemuxBackendPreference::Native, selection: None, proxy_override: None,
        save_dir: None, queue_id: None, start_now: None, completion_action: None,
    }).await;
    let MessageBody::DownloadDecision { accepted: true, task_id: Some(tid), .. } = dec.body else {
        panic!("expected accepted media DownloadDecision");
    };

    let target_video = dir.join("Video").join("clip.mp4");
    let work_dir = adm_media::media_work_dir_in_temp(&target_video, Some(&temp_dir));

    timeout(Duration::from_secs(6), async {
        while !work_dir.join("index.json").exists() {
            sleep(Duration::from_millis(30)).await;
        }
    }).await.expect("expected .admmedia/index.json inside temp_dir");
    assert!(dir_entries(&dir.join("Video")).is_empty(), "target Video dir must stay empty during fetch");

    let _ = send_req(&mut ws, 4, MessageBody::CancelTask { task_id: tid.clone() }).await;
    sleep(Duration::from_millis(200)).await;
    assert!(work_dir.exists(), ".admmedia must remain in temp_dir while paused");
    assert!(dir_entries(&dir.join("Video")).is_empty());

    gate.store(true, Ordering::SeqCst);
    let _ = send_req(&mut ws, 5, MessageBody::ResumeTask { task_id: tid.clone() }).await;
    let (st, _, out) = wait_terminal(&mut ws, &tid).await;
    assert!(st.starts_with("completed"), "expected completed media status, got {st}");
    assert_eq!(PathBuf::from(&out), target_video);

    let bytes = std::fs::read(&target_video).unwrap();
    assert!(bytes.len() > 32 * 1024 && &bytes[4..8] == b"ftyp", "final MP4 must be valid fMP4");
    assert!(dir_entries(&temp_dir).is_empty(), "temp_dir must be empty after media finalize");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&temp_dir);
}
