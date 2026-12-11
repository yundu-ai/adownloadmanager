mod common;

use adm_ipc::{Envelope, MessageBody, RemuxBackendPreference};
use adm_media::parse_boxes;
use common::{
    connect_ws, make_fmp4_init, make_fmp4_seg, send_and_wait_reply, spawn_mock_range_server,
    spawn_static_media_server, spawn_test_daemon, temp_test_dir, wait_for_tasks_completed,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::time::{sleep, timeout, Duration, Instant};
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn concurrent_downloads_share_single_global_bandwidth_cap() {
    let dir = temp_test_dir("global_shared");
    let token = "aaaa1111bbbb2222cccc3333dddd4444";
    let payload: Vec<u8> = (0..(160 * 1024))
        .map(|i| ((i * 13 + 3) & 0xFF) as u8)
        .collect();
    let url = spawn_mock_range_server(Arc::new(payload.clone()), 0, 0).await;
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let mut ws = connect_ws(addr, token).await;
    let mut observer = connect_ws(addr, token).await;

    // Enable global shared Speed Limiter at 128 KiB/s
    let reply = send_and_wait_reply(
        &mut ws,
        1,
        MessageBody::SetGlobalSpeedLimiter {
            enabled: true,
            limit_kbps: 128,
        },
    )
    .await;
    match reply.body {
        MessageBody::SettingsUpdated { settings, .. } => {
            assert!(settings.speed_limiter_enabled);
            assert_eq!(settings.global_speed_limit_kbps, 128);
        }
        other => panic!("expected SettingsUpdated, got {other:?}"),
    }

    // Verify SettingsUpdated broadcast reached second client
    let saw_broadcast = timeout(Duration::from_secs(3), async {
        while let Some(Ok(Message::Text(txt))) = observer.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::SettingsUpdated { settings, .. } = env.body {
                if settings.speed_limiter_enabled && settings.global_speed_limit_kbps == 128 {
                    return true;
                }
            }
        }
        false
    })
    .await
    .unwrap();
    assert!(
        saw_broadcast,
        "SettingsUpdated must broadcast to other WS clients"
    );

    // Start 2 concurrent downloads of 160 KiB each (total = 320 KiB)
    let started = Instant::now();
    let d1 = send_and_wait_reply(
        &mut ws,
        2,
        MessageBody::DownloadFile {
            url: format!("{url}?part=a"),
            filename: Some("shared_a.bin".into()),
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
    let d2 = send_and_wait_reply(
        &mut ws,
        3,
        MessageBody::DownloadFile {
            url: format!("{url}?part=b"),
            filename: Some("shared_b.bin".into()),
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

    let MessageBody::DownloadDecision {
        task_id: Some(id1), ..
    } = d1.body
    else {
        panic!("expected task_id for d1");
    };
    let MessageBody::DownloadDecision {
        task_id: Some(id2), ..
    } = d2.body
    else {
        panic!("expected task_id for d2");
    };

    wait_for_tasks_completed(&mut ws, &[id1, id2], Duration::from_secs(12)).await;
    let elapsed = started.elapsed();

    // 320 KiB total at 128 KiB/s shared cap => theoretical ~2.5s.
    // If each task had its own 128 KiB/s bucket (2x = 256 KiB/s), it would finish in ~1.25s.
    assert!(
        elapsed >= Duration::from_millis(1900),
        "2 concurrent 160 KiB tasks under 128 KiB/s global cap finished too fast ({elapsed:?}); global bucket is not shared!"
    );
    let combined_kbps = 320.0 / elapsed.as_secs_f64();
    assert!(
        combined_kbps <= 170.0,
        "combined throughput {combined_kbps:.1} KiB/s exceeded shared 128 KiB/s ceiling"
    );

    assert_eq!(
        std::fs::read(dir.join("General").join("shared_a.bin")).unwrap(),
        payload
    );
    assert_eq!(
        std::fs::read(dir.join("General").join("shared_b.bin")).unwrap(),
        payload
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn per_task_speed_limit_caps_individual_task_below_global_cap() {
    let dir = temp_test_dir("per_task");
    let token = "bbbb2222cccc3333dddd4444eeee5555";
    let payload: Vec<u8> = (0..(160 * 1024))
        .map(|i| ((i * 7 + 5) & 0xFF) as u8)
        .collect();
    let url = spawn_mock_range_server(Arc::new(payload.clone()), 0, 0).await;
    let (addr, _mgr, store) = spawn_test_daemon(dir.clone(), token).await;

    let mut ws = connect_ws(addr, token).await;

    // Generous global cap: 512 KiB/s
    let _ = send_and_wait_reply(
        &mut ws,
        1,
        MessageBody::SetGlobalSpeedLimiter {
            enabled: true,
            limit_kbps: 512,
        },
    )
    .await;

    let started = Instant::now();
    // Task A: capped per-task to 64 KiB/s, then updated dynamically to 56 KiB/s
    let dec_a = send_and_wait_reply(
        &mut ws,
        2,
        MessageBody::DownloadFile {
            url: format!("{url}?task=slow"),
            filename: Some("slow_task.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(2),
            speed_limit_bps: Some(64 * 1024),
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    // Task B: no per-task cap (obeys 512 KiB/s global cap)
    let dec_b = send_and_wait_reply(
        &mut ws,
        3,
        MessageBody::DownloadFile {
            url: format!("{url}?task=fast"),
            filename: Some("fast_task.bin".into()),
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

    let MessageBody::DownloadDecision {
        task_id: Some(id_a),
        ..
    } = dec_a.body
    else {
        panic!("expected task_id for A");
    };
    let MessageBody::DownloadDecision {
        task_id: Some(id_b),
        ..
    } = dec_b.body
    else {
        panic!("expected task_id for B");
    };

    // Dynamically adjust Task A via SetTaskSpeedLimit to 56 KiB/s and confirm SQLite persistence
    let set_rep = send_and_wait_reply(
        &mut ws,
        4,
        MessageBody::SetTaskSpeedLimit {
            task_id: id_a.clone(),
            rate_bps: Some(56 * 1024),
        },
    )
    .await;
    assert!(matches!(set_rep.body, MessageBody::Ack { ok: true, .. }));
    assert_eq!(
        store.get_task(&id_a).unwrap().unwrap().speed_limit_bps,
        Some(56 * 1024)
    );

    let done =
        wait_for_tasks_completed(&mut ws, &[id_a.clone(), id_b.clone()], Duration::from_secs(12))
            .await;
    let dur_a = done[&id_a].duration_since(started);
    let dur_b = done[&id_b].duration_since(started);

    assert!(
        dur_b < Duration::from_millis(1500),
        "uncapped task B under 512 KiB/s global cap should finish fast, took {dur_b:?}"
    );
    assert!(
        dur_a >= Duration::from_millis(1900),
        "per-task capped task A (56 KiB/s) should take >= 1.9s, took {dur_a:?}"
    );
    assert!(
        dur_a > dur_b + Duration::from_millis(800),
        "task A ({dur_a:?}) must be noticeably slower than task B ({dur_b:?})"
    );

    assert_eq!(
        std::fs::read(dir.join("General").join("slow_task.bin")).unwrap(),
        payload
    );
    assert_eq!(
        std::fs::read(dir.join("General").join("fast_task.bin")).unwrap(),
        payload
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn dynamic_toggle_off_and_on_takes_effect_immediately_on_active_download() {
    let dir = temp_test_dir("dynamic_toggle");
    let token = "cccc3333dddd4444eeee5555ffff6666";
    let payload: Vec<u8> = (0..(256 * 1024))
        .map(|i| ((i * 29 + 11) & 0xFF) as u8)
        .collect();
    let fast_url = spawn_mock_range_server(Arc::new(payload.clone()), 0, 0).await;
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let mut ws = connect_ws(addr, token).await;

    // Part 1: Start heavily throttled (32 KiB/s -> 256 KiB would take ~8s), then toggle OFF mid-flight.
    let _ = send_and_wait_reply(
        &mut ws,
        1,
        MessageBody::SetGlobalSpeedLimiter {
            enabled: true,
            limit_kbps: 32,
        },
    )
    .await;

    let dec1 = send_and_wait_reply(
        &mut ws,
        2,
        MessageBody::DownloadFile {
            url: fast_url,
            filename: Some("toggle_off.bin".into()),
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
    let MessageBody::DownloadDecision {
        task_id: Some(id1), ..
    } = dec1.body
    else {
        panic!("expected task_id");
    };

    sleep(Duration::from_millis(400)).await;
    let toggled_off_at = Instant::now();
    let rep_off = send_and_wait_reply(
        &mut ws,
        3,
        MessageBody::SetGlobalSpeedLimiter {
            enabled: false,
            limit_kbps: 32,
        },
    )
    .await;
    assert!(matches!(
        rep_off.body,
        MessageBody::SettingsUpdated { ref settings, .. }
            if !settings.speed_limiter_enabled && settings.global_speed_limit_kbps == 32
    ));

    let done1 = wait_for_tasks_completed(&mut ws, &[id1.clone()], Duration::from_secs(5)).await;
    let after_toggle_off = done1[&id1].duration_since(toggled_off_at);
    assert!(
        after_toggle_off < Duration::from_millis(1500),
        "toggling Speed Limiter OFF should unblock active download immediately, took {after_toggle_off:?}"
    );
    assert_eq!(
        std::fs::read(dir.join("General").join("toggle_off.bin")).unwrap(),
        payload
    );

    // Part 2: Start with Speed Limiter OFF on a slightly paced stream, then toggle ON mid-flight at 64 KiB/s.
    let paced_payload: Vec<u8> = (0..(192 * 1024))
        .map(|i| ((i * 5 + 1) & 0xFF) as u8)
        .collect();
    let paced_url = spawn_mock_range_server(Arc::new(paced_payload.clone()), 120, 2).await;

    let started2 = Instant::now();
    let dec2 = send_and_wait_reply(
        &mut ws,
        4,
        MessageBody::DownloadFile {
            url: paced_url,
            filename: Some("toggle_on.bin".into()),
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
    let MessageBody::DownloadDecision {
        task_id: Some(id2), ..
    } = dec2.body
    else {
        panic!("expected task_id 2");
    };

    sleep(Duration::from_millis(100)).await;
    let rep_on = send_and_wait_reply(
        &mut ws,
        5,
        MessageBody::SetGlobalSpeedLimiter {
            enabled: true,
            limit_kbps: 64,
        },
    )
    .await;
    assert!(matches!(
        rep_on.body,
        MessageBody::SettingsUpdated { ref settings, .. }
            if settings.speed_limiter_enabled && settings.global_speed_limit_kbps == 64
    ));

    let done2 = wait_for_tasks_completed(&mut ws, &[id2.clone()], Duration::from_secs(12)).await;
    let total2 = done2[&id2].duration_since(started2);
    assert!(
        total2 >= Duration::from_millis(1800),
        "toggling Speed Limiter ON mid-download must throttle remaining transfer, took only {total2:?}"
    );
    assert_eq!(
        std::fs::read(dir.join("General").join("toggle_on.bin")).unwrap(),
        paced_payload
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn media_dash_download_respects_shared_global_speed_limiter() {
    let dir = temp_test_dir("media_dash");
    let token = "dddd4444eeee5555ffff666600001111";

    let mpd = r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD mediaPresentationDuration="PT16S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" duration="4000" initialization="/init_$RepresentationID$.mp4" media="/seg_$RepresentationID$_$Number$.m4s" startNumber="1"/>
      <Representation id="v720" bandwidth="2000000" width="1280" height="720"/>
    </AdaptationSet>
  </Period>
</MPD>"#;

    let mut routes = HashMap::new();
    routes.insert("/stream.mpd".into(), mpd.as_bytes().to_vec());
    routes.insert("/init_v720.mp4".into(), make_fmp4_init(1));
    // 4 fragments * 64 KiB = 256 KiB total media payload
    for seq in 1..=4u32 {
        routes.insert(
            format!("/seg_v720_{seq}.m4s"),
            make_fmp4_seg(1, seq, (seq * 0x11) as u8, 64 * 1024),
        );
    }
    let base = spawn_static_media_server(routes).await;
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(addr, token).await;

    // Enable global Speed Limiter at 96 KiB/s => 256 KiB should take ~2.5s
    let _ = send_and_wait_reply(
        &mut ws,
        1,
        MessageBody::SetGlobalSpeedLimiter {
            enabled: true,
            limit_kbps: 96,
        },
    )
    .await;

    let started = Instant::now();
    let dec = send_and_wait_reply(
        &mut ws,
        2,
        MessageBody::DownloadMedia {
            manifest_url: format!("{base}/stream.mpd"),
            filename: Some("throttled_media.mp4".into()),
            headers: HashMap::new(),
            remux_backend: RemuxBackendPreference::Native,
            selection: None,
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        accepted: true,
        task_id: Some(task_id),
        ..
    } = dec.body
    else {
        panic!(
            "expected accepted DownloadDecision for media, got {:?}",
            dec.body
        );
    };

    wait_for_tasks_completed(&mut ws, &[task_id], Duration::from_secs(12)).await;
    let elapsed = started.elapsed();

    assert!(
        elapsed >= Duration::from_millis(1900),
        "DASH Media Stream (256 KiB) under 96 KiB/s global Speed Limiter finished too fast ({elapsed:?})"
    );
    let out_bytes = std::fs::read(dir.join("Video").join("throttled_media.mp4")).unwrap();
    let boxes = parse_boxes(&out_bytes).unwrap();
    assert_eq!(&boxes[0].box_type, b"ftyp");
    assert_eq!(&boxes[1].box_type, b"moov");

    let _ = std::fs::remove_dir_all(&dir);
}
