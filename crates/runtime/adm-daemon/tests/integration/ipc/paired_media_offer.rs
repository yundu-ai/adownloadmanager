//! End-to-end tests verifying that browser-initiated paired video+audio split streams
//! open the Download Offer confirmation popup (and launch GUI when closed), then download
//! and pure-Rust remux upon StartNow — while respecting `silent_download_mode`.

use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{
    Envelope, MediaSelectionDto, MessageBody, OfferAction, RemuxBackendPreference,
};
use adm_media::{inspect_mp4_tracks, Mp4Box};
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

fn serialize_boxes(boxes: &[Mp4Box]) -> Vec<u8> {
    boxes.iter().flat_map(Mp4Box::serialize).collect()
}

fn make_fmp4(handler: &[u8; 4], timescale: u32, fill: u8) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5mp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd_p[16..20].copy_from_slice(&5000u32.to_be_bytes());
    mvhd_p[96..100].copy_from_slice(&2u32.to_be_bytes());
    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&1u32.to_be_bytes());
    let mut mdhd_p = vec![0u8; 24];
    mdhd_p[12..16].copy_from_slice(&timescale.to_be_bytes());
    mdhd_p[16..20].copy_from_slice(&(timescale * 5).to_be_bytes());
    let mut hdlr_p = vec![0u8; 25];
    hdlr_p[8..12].copy_from_slice(handler);
    let mdia = Mp4Box::new(
        *b"mdia",
        serialize_boxes(&[Mp4Box::new(*b"mdhd", mdhd_p), Mp4Box::new(*b"hdlr", hdlr_p)]),
    );
    let trak = Mp4Box::new(*b"trak", serialize_boxes(&[Mp4Box::new(*b"tkhd", tkhd_p), mdia]));
    let mut trex_p = vec![0u8; 24];
    trex_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
    let mvex = Mp4Box::new(*b"mvex", Mp4Box::new(*b"trex", trex_p).serialize());
    let moov = Mp4Box::new(
        *b"moov",
        serialize_boxes(&[Mp4Box::new(*b"mvhd", mvhd_p), trak, mvex]),
    );
    let mut mfhd_p = vec![0u8; 8];
    mfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    let mut tfhd_p = vec![0u8; 8];
    tfhd_p[1] = 0x02;
    tfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    let traf = Mp4Box::new(*b"traf", Mp4Box::new(*b"tfhd", tfhd_p).serialize());
    let moof = Mp4Box::new(
        *b"moof",
        serialize_boxes(&[Mp4Box::new(*b"mfhd", mfhd_p), traf]),
    );
    let mdat = Mp4Box::new(*b"mdat", vec![fill; 8192]);
    serialize_boxes(&[ftyp, moov, moof, mdat])
}

async fn spawn_media_server(routes: HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first = req.lines().next().unwrap_or("");
                let mut parts = first.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
                let Some(body) = routes.get(path) else {
                    let _ = sock
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                };
                let total = body.len();
                if method == "HEAD" {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nContent-Type: video/mp4\r\nConnection: close\r\n\r\n"
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    return;
                }
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nContent-Type: video/mp4\r\nConnection: close\r\n\r\n"
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(body).await;
            });
        }
    });
    format!("http://{addr}")
}

type WsConn =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn send_req(ws: &mut WsConn, seq: u64, body: MessageBody) -> Envelope {
    let txt = serde_json::to_string(&Envelope::request(seq, body)).unwrap();
    ws.send(Message::Text(txt.into())).await.unwrap();
    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(t))) = ws.next().await {
            if let Ok(env) = serde_json::from_str::<Envelope>(&t) {
                if env.reply_to == Some(seq) {
                    return env;
                }
            }
        }
        panic!("WS closed waiting for reply to seq {seq}");
    })
    .await
    .unwrap()
}

async fn wait_task_completed(ws: &mut WsConn, target_id: &str) -> String {
    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(t))) = ws.next().await {
            if let Ok(env) = serde_json::from_str::<Envelope>(&t) {
                if let MessageBody::TaskProgress {
                    task_id,
                    status,
                    output_path,
                    ..
                } = env.body
                {
                    if task_id == target_id && status.starts_with("completed") {
                        return output_path;
                    }
                    if task_id == target_id && status.starts_with("failed") {
                        panic!("task {target_id} failed: {status}");
                    }
                }
            }
        }
        panic!("WS closed before task {target_id} completed");
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn paired_media_offer_opens_popup_and_remuxes_on_confirm_and_respects_silent_mode() {
    let mut routes = HashMap::new();
    routes.insert("/v1/media-video-avc1/".into(), make_fmp4(b"vide", 1000, 0xAA));
    routes.insert("/a1/media-audio-und-mp4a/".into(), make_fmp4(b"soun", 48_000, 0xBB));
    routes.insert("/v2/media-video-avc1/".into(), make_fmp4(b"vide", 1000, 0xCC));
    routes.insert("/a2/media-audio-und-mp4a/".into(), make_fmp4(b"soun", 48_000, 0xDD));
    let base = spawn_media_server(routes).await;

    let tmp = std::env::temp_dir().join(format!("adm_media_offer_e2e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let token = "offer-media-token";
    let platform = Arc::new(FakeOsPlatform::new());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ws_port = listener.local_addr().unwrap().port();
    let mgr = DownloadManager::with_platform(
        tmp.clone(),
        token.to_string(),
        ws_port,
        TaskStore::open_in_memory().unwrap(),
        platform.clone(),
    )
    .unwrap();
    let srv_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, srv_mgr).await;
    });

    let ws_url = format!("ws://127.0.0.1:{ws_port}/?token={token}");
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    let (mut obs, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();

    // 1. Default non-silent mode: OfferDownload with paired audio -> pending confirmation + LaunchGui
    let dec = send_req(
        &mut ws,
        1,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: None,
            url: format!("{base}/v1/media-video-avc1/"),
            final_url: None,
            filename: Some("抖音带声音.mp4".into()),
            mime: Some("video/mp4".into()),
            file_size: None,
            referer: Some("https://www.douyin.com/".into()),
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: Some("GET".into()),
            post_body_b64: None,
            proxy_override: None,
            media_selection: Some(MediaSelectionDto {
                audio_url: Some(format!("{base}/a1/media-audio-und-mp4a/")),
                ..Default::default()
            }),
            remux_backend: Some(RemuxBackendPreference::Native),
            ..Default::default()
        }),
    )
    .await;

    let MessageBody::DownloadDecision {
        pending_confirmation: true,
        offer_id: Some(offer_id),
        ..
    } = dec.body
    else {
        panic!("expected pending_confirmation OfferDownload, got {:?}", dec.body);
    };
    assert!(
        platform.actions().contains(&PlatformAction::LaunchGui),
        "offer with no GUI connected must auto-launch adm-desktop"
    );

    let pending_list = send_req(&mut ws, 2, MessageBody::ListPendingOffers).await;
    let MessageBody::PendingOffersList { offers } = pending_list.body else {
        panic!("expected PendingOffersList");
    };
    let dto = offers.iter().find(|o| o.offer_id == offer_id).unwrap();
    assert!(dto.is_media_stream);
    assert_eq!(dto.media_mode.as_deref(), Some("paired_av"));
    assert_eq!(dto.category, "Video");

    // Confirm StartNow -> downloads both tracks & pure-Rust remuxes into dual-track MP4
    let ack = send_req(
        &mut ws,
        3,
        MessageBody::RespondDownloadOffer {
            offer_id: offer_id.clone(),
            action: OfferAction::StartNow,
            filename: Some("确认后抖音.mp4".into()),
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
    assert!(matches!(ack.body, MessageBody::Ack { ok: true, .. }));

    let resolved_tid = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(t))) = obs.next().await {
            if let Ok(env) = serde_json::from_str::<Envelope>(&t) {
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
        }
        panic!("missing DownloadOfferResolved");
    })
    .await
    .unwrap();

    let out_path = wait_task_completed(&mut obs, &resolved_tid).await;
    let summary = inspect_mp4_tracks(std::path::Path::new(&out_path)).unwrap();
    assert!(summary.has_video && summary.has_audio);

    // 2. Silent mode: skips confirmation popup, no LaunchGui, immediately downloads & remuxes
    let mut cfg = mgr.settings().await;
    cfg.silent_download_mode = true;
    send_req(&mut ws, 4, MessageBody::UpdateSettings { settings: cfg }).await;
    let actions_before = platform.actions().len();

    let silent_dec = send_req(
        &mut ws,
        5,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: None,
            url: format!("{base}/v2/media-video-avc1/"),
            final_url: None,
            filename: Some("静默混流.mp4".into()),
            mime: Some("video/mp4".into()),
            file_size: None,
            referer: None,
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: Some("GET".into()),
            post_body_b64: None,
            proxy_override: None,
            media_selection: Some(MediaSelectionDto {
                audio_url: Some(format!("{base}/a2/media-audio-und-mp4a/")),
                ..Default::default()
            }),
            remux_backend: Some(RemuxBackendPreference::Native),
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::DownloadDecision {
        accepted: true,
        pending_confirmation: false,
        task_id: Some(silent_tid),
        ..
    } = silent_dec.body
    else {
        panic!("expected immediate silent DownloadDecision, got {:?}", silent_dec.body);
    };
    assert!(
        !platform.actions()[actions_before..].contains(&PlatformAction::LaunchGui),
        "silent mode must not trigger LaunchGui"
    );

    let silent_path = wait_task_completed(&mut obs, &silent_tid).await;
    let silent_tracks = inspect_mp4_tracks(std::path::Path::new(&silent_path)).unwrap();
    assert!(silent_tracks.has_video && silent_tracks.has_audio);

    let _ = std::fs::remove_dir_all(&tmp);
}
