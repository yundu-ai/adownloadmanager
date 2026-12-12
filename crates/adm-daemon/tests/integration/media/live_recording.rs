use crate::common;
use adm_ipc::{Envelope, MessageBody, RemuxBackendPreference};
use adm_media::{default_media_work_dir, parse_boxes};
use crate::common::{
    connect_ws, list_tasks, make_fmp4_init, make_fmp4_seg, send_req, spawn_test_daemon,
    temp_test_dir, wait_for_tasks_completed,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn spawn_live_mock_server<F>(
    manifest_path: &'static str,
    manifest_fn: F,
    static_routes: HashMap<String, Vec<u8>>,
) -> String
where
    F: Fn(usize) -> String + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let polls = Arc::new(AtomicUsize::new(0));
    let manifest_fn = Arc::new(manifest_fn);
    let routes = Arc::new(static_routes);

    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let polls = polls.clone();
            let manifest_fn = manifest_fn.clone();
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
                let path_no_query = path.split('?').next().unwrap_or(path);
                let body = if path_no_query == manifest_path {
                    let round = polls.fetch_add(1, Ordering::SeqCst);
                    Some(manifest_fn(round).into_bytes())
                } else {
                    routes.get(path_no_query).cloned()
                };
                if let Some(data) = body {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&data).await;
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

fn build_hls_live_routes(count: u32, seg_payload_len: usize) -> HashMap<String, Vec<u8>> {
    let mut routes = HashMap::new();
    routes.insert("/init.mp4".into(), make_fmp4_init(1));
    for i in 0..count {
        routes.insert(
            format!("/seg_{i}.m4s"),
            make_fmp4_seg(1, i + 1, 0x30 + (i % 32) as u8, seg_payload_len),
        );
    }
    routes
}

async fn start_live_media(
    ws: &mut common::WsClient,
    seq: &mut u64,
    manifest_url: String,
    filename: &str,
) -> String {
    *seq += 1;
    let dec = send_req(
        ws,
        *seq,
        MessageBody::DownloadMedia {
            manifest_url,
            filename: Some(filename.into()),
            headers: HashMap::new(),
            remux_backend: RemuxBackendPreference::Native,
            selection: None,
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    match dec.body {
        MessageBody::DownloadDecision {
            accepted: true,
            task_id: Some(tid),
            ..
        } => tid,
        other => panic!("expected accepted DownloadDecision, got {other:?}"),
    }
}

#[tokio::test]
async fn live_hls_probe_records_incrementally_persists_sqlite_and_saves_on_stop() {
    let dir = temp_test_dir("v2_06_live_hls");
    let token = "tok_v2_06_hls";
    let (addr, mgr, store) = spawn_test_daemon(dir.clone(), token).await;
    mgr.set_live_recording_overrides(None, None, Some(40));

    let base = spawn_live_mock_server(
        "/live.m3u8",
        |round| {
            let start = round.min(12);
            format!(
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:{start}\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:2.0,\nseg_{start}.m4s\n#EXTINF:2.0,\nseg_{}.m4s\n",
                start + 1
            )
        },
        build_hls_live_routes(15, 768),
    )
    .await;

    let manifest_url = format!("{base}/live.m3u8");
    let mut ws = connect_ws(addr, token).await;

    // 1. Probe reports `is_live: true`.
    let probed = send_req(
        &mut ws,
        1,
        MessageBody::ProbeMedia {
            manifest_url: manifest_url.clone(),
            headers: HashMap::new(),
            page_title: Some("News Live".into()),
        },
    )
    .await;
    let MessageBody::MediaProbeResult { result } = probed.body else {
        panic!("expected MediaProbeResult, got {:?}", probed.body);
    };
    assert_eq!(result.protocol, "HLS");
    assert!(result.is_live, "live HLS probe must set is_live=true");
    assert!(result.duration_secs.is_none());

    // 2. Start recording via DownloadMedia.
    let mut seq = 1u64;
    let tid = start_live_media(&mut ws, &mut seq, manifest_url, "news_live.mp4").await;

    // 3. Observe incremental `recording` progress across multiple refreshes (`recorded_duration_secs >= 6`).
    let mut observed_bytes = 0u64;
    let mut observed_dur = 0u64;
    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id,
                downloaded_bytes,
                status,
                is_live_recording,
                recorded_duration_secs,
                ..
            } = env.body
            {
                if task_id == tid && status == "recording" {
                    assert!(is_live_recording);
                    observed_bytes = observed_bytes.max(downloaded_bytes);
                    observed_dur = observed_dur.max(recorded_duration_secs);
                    if recorded_duration_secs >= 6 && downloaded_bytes > 2000 {
                        break;
                    }
                }
            }
        }
    })
    .await
    .expect("timed out waiting for incremental live recording progress");
    assert!(observed_dur >= 6);
    assert!(observed_bytes > 2000);

    // Verify SQLite already persisted live recording fields while active.
    let mid_row = store.get_task(&tid).unwrap().unwrap();
    assert!(mid_row.is_live_recording);
    assert!(mid_row.recorded_duration_secs >= 6);

    // 4. Send StopLiveRecording -> immediately remux & save, mark completed.
    let stop_ack = send_req(
        &mut ws,
        3,
        MessageBody::StopLiveRecording {
            task_id: tid.clone(),
        },
    )
    .await;
    assert!(matches!(stop_ack.body, MessageBody::Ack { ok: true, .. }));

    wait_for_tasks_completed(&mut ws, &[tid.clone()], Duration::from_secs(10)).await;

    let out_file = dir.join("Video").join("news_live.mp4");
    assert!(out_file.exists(), "StopLiveRecording must publish final MP4");
    assert!(
        !default_media_work_dir(&out_file).exists(),
        "temp fragment dir must be removed after save"
    );
    let boxes = parse_boxes(&std::fs::read(&out_file).unwrap()).unwrap();
    assert_eq!(&boxes[0].box_type, b"ftyp");
    assert_eq!(&boxes[1].box_type, b"moov");
    assert!(boxes.iter().filter(|b| &b.box_type == b"moof").count() >= 3);

    // Verify SQLite completed state persists `is_live_recording` & `recorded_duration_secs`.
    let final_row = store.get_task(&tid).unwrap().unwrap();
    assert!(final_row.status.starts_with("completed"));
    assert!(final_row.is_live_recording);
    assert!(final_row.recorded_duration_secs >= 6);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn live_dynamic_dash_probe_records_and_saves_muxed_mp4_on_stop() {
    let dir = temp_test_dir("v2_06_live_dash");
    let token = "tok_v2_06_dash";
    let (addr, mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    mgr.set_live_recording_overrides(None, None, Some(40));

    let mut routes = HashMap::new();
    routes.insert("/init_v.mp4".into(), make_fmp4_init(1));
    routes.insert("/init_a.mp4".into(), make_fmp4_init(1));
    for i in 1..=10u32 {
        routes.insert(
            format!("/v_{i}.m4s"),
            make_fmp4_seg(1, i, 0x50 + i as u8, 512),
        );
        routes.insert(
            format!("/a_{i}.m4s"),
            make_fmp4_seg(1, i, 0xA0 + i as u8, 256),
        );
    }

    let base = spawn_live_mock_server(
        "/live.mpd",
        |round| {
            let start = (round + 1).min(7);
            let t0 = (start - 1) * 2000;
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD type="dynamic" minimumUpdatePeriod="PT0.1S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="/init_v.mp4" media="/v_$Number$.m4s" startNumber="{start}">
        <SegmentTimeline>
          <S t="{t0}" d="2000" r="1"/>
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v720" bandwidth="2500000" width="1280" height="720"/>
    </AdaptationSet>
    <AdaptationSet mimeType="audio/mp4" contentType="audio">
      <SegmentTemplate timescale="1000" initialization="/init_a.mp4" media="/a_$Number$.m4s" startNumber="{start}">
        <SegmentTimeline>
          <S t="{t0}" d="2000" r="1"/>
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="a128" bandwidth="128000"/>
    </AdaptationSet>
  </Period>
</MPD>"#
            )
        },
        routes,
    )
    .await;

    let manifest_url = format!("{base}/live.mpd");
    let mut ws = connect_ws(addr, token).await;

    let probed = send_req(
        &mut ws,
        1,
        MessageBody::ProbeMedia {
            manifest_url: manifest_url.clone(),
            headers: HashMap::new(),
            page_title: Some("DASH Live".into()),
        },
    )
    .await;
    let MessageBody::MediaProbeResult { result } = probed.body else {
        panic!("expected MediaProbeResult");
    };
    assert_eq!(result.protocol, "DASH");
    assert!(result.is_live);

    let mut seq = 1u64;
    let tid = start_live_media(&mut ws, &mut seq, manifest_url, "dash_live.mp4").await;

    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id,
                status,
                recorded_duration_secs,
                ..
            } = env.body
            {
                if task_id == tid && status == "recording" && recorded_duration_secs >= 6 {
                    break;
                }
            }
        }
    })
    .await
    .expect("timed out waiting for dynamic DASH live progress");

    let stop_ack = send_req(
        &mut ws,
        3,
        MessageBody::StopLiveRecording {
            task_id: tid.clone(),
        },
    )
    .await;
    assert!(matches!(stop_ack.body, MessageBody::Ack { ok: true, .. }));
    wait_for_tasks_completed(&mut ws, &[tid], Duration::from_secs(10)).await;

    let out_file = dir.join("Video").join("dash_live.mp4");
    let boxes = parse_boxes(&std::fs::read(&out_file).unwrap()).unwrap();
    assert_eq!(&boxes[0].box_type, b"ftyp");
    assert_eq!(&boxes[1].box_type, b"moov");
    let fills: Vec<u8> = boxes
        .iter()
        .filter(|b| &b.box_type == b"mdat")
        .map(|b| b.payload[0])
        .collect();
    assert!(fills.iter().any(|&b| (0x50..0x60).contains(&b)));
    assert!(fills.iter().any(|&b| (0xA0..0xB0).contains(&b)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn live_recording_safety_caps_auto_save_and_delete_task_discards_cleanly() {
    let dir = temp_test_dir("v2_06_caps_delete");
    let token = "tok_v2_06_caps";
    let (addr, mgr, store) = spawn_test_daemon(dir.clone(), token).await;

    let base = spawn_live_mock_server(
        "/live.m3u8",
        |round| {
            let start = round.min(16);
            format!(
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:{start}\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:2.0,\nseg_{start}.m4s\n#EXTINF:2.0,\nseg_{}.m4s\n",
                start + 1
            )
        },
        build_hls_live_routes(20, 1024),
    )
    .await;

    let mut ws = connect_ws(addr, token).await;
    let mut seq = 10u64;

    // 1. Byte safety cap triggers automatic clean stop-and-remux save without manual StopLiveRecording.
    mgr.set_live_recording_overrides(Some(0), Some(2600), Some(30));
    let cap_tid = start_live_media(
        &mut ws,
        &mut seq,
        format!("{base}/live.m3u8?case=bytes"),
        "capped_auto_save.mp4",
    )
    .await;

    wait_for_tasks_completed(&mut ws, &[cap_tid.clone()], Duration::from_secs(10)).await;
    let capped_file = dir.join("Video").join("capped_auto_save.mp4");
    assert!(capped_file.exists(), "byte safety cap must auto-save valid MP4");
    let boxes = parse_boxes(&std::fs::read(&capped_file).unwrap()).unwrap();
    assert_eq!(&boxes[0].box_type, b"ftyp");
    let cap_row = store.get_task(&cap_tid).unwrap().unwrap();
    assert!(cap_row.is_live_recording);
    assert!(cap_row.status.starts_with("completed"));

    // 2. Duration safety cap triggers automatic clean stop-and-remux save at 4s.
    mgr.set_live_recording_overrides(Some(4), Some(0), Some(30));
    let dur_tid = start_live_media(
        &mut ws,
        &mut seq,
        format!("{base}/live.m3u8?case=dur"),
        "capped_dur_save.mp4",
    )
    .await;

    wait_for_tasks_completed(&mut ws, &[dur_tid.clone()], Duration::from_secs(10)).await;
    let dur_file = dir.join("Video").join("capped_dur_save.mp4");
    assert!(dur_file.exists(), "duration safety cap must auto-save valid MP4");
    let dur_row = store.get_task(&dur_tid).unwrap().unwrap();
    assert!(dur_row.is_live_recording);
    assert_eq!(dur_row.recorded_duration_secs, 4);

    // 3. DeleteTask during active recording aborts & discards temp fragments without creating output file.
    mgr.set_live_recording_overrides(Some(0), Some(0), Some(50));
    let del_tid = start_live_media(
        &mut ws,
        &mut seq,
        format!("{base}/live.m3u8?case=del"),
        "discarded_live.mp4",
    )
    .await;

    // Wait until recording has captured at least one fragment.
    timeout(Duration::from_secs(10), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id,
                status,
                downloaded_bytes,
                ..
            } = env.body
            {
                if task_id == del_tid && status == "recording" && downloaded_bytes > 0 {
                    break;
                }
            }
        }
    })
    .await
    .expect("timed out waiting for live recording to start");

    let del_ack = send_req(
        &mut ws,
        seq,
        MessageBody::DeleteTask {
            task_id: del_tid.clone(),
            delete_file: false,
        },
    )
    .await;
    seq += 1;
    assert!(matches!(del_ack.body, MessageBody::Ack { ok: true, .. }));
    sleep(Duration::from_millis(120)).await;

    let discarded_file = dir.join("Video").join("discarded_live.mp4");
    assert!(
        !discarded_file.exists(),
        "DeleteTask during live recording must NOT create final output file"
    );
    assert!(
        !default_media_work_dir(&discarded_file).exists(),
        "DeleteTask during live recording must remove temporary work dir"
    );
    let tasks = list_tasks(&mut ws, &mut seq).await;
    assert!(!tasks.iter().any(|t| t.task_id == del_tid));
    assert!(store.get_task(&del_tid).unwrap().is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
