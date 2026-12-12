mod common;

use adm_ipc::{Envelope, MediaSelectionDto, MessageBody, RemuxBackendPreference};
use adm_media::parse_boxes;
use common::{
    connect_ws, make_fmp4_init, make_fmp4_seg, send_req, spawn_static_media_server,
    spawn_test_daemon, temp_test_dir, wait_for_tasks_completed,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn probes_multi_bitrate_dash_and_downloads_selected_variant() {
    let dir = temp_test_dir("t13_dash_probe");
    let token = "tok_t13_dash";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let mpd = r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" duration="5000" initialization="init_$RepresentationID$.mp4" media="seg_$RepresentationID$_$Number$.m4s" startNumber="1"/>
      <Representation id="v1080" bandwidth="5000000" width="1920" height="1080" frameRate="60" codecs="avc1.640028"/>
      <Representation id="v720" bandwidth="1500000" width="1280" height="720" frameRate="30" codecs="avc1.64001f"/>
    </AdaptationSet>
    <AdaptationSet mimeType="audio/mp4" contentType="audio" lang="en">
      <SegmentTemplate timescale="1000" duration="5000" initialization="init_$RepresentationID$.mp4" media="seg_$RepresentationID$_$Number$.m4s" startNumber="1"/>
      <Representation id="a_en" bandwidth="192000" codecs="mp4a.40.2"/>
    </AdaptationSet>
    <AdaptationSet mimeType="audio/mp4" contentType="audio" lang="zh">
      <SegmentTemplate timescale="1000" duration="5000" initialization="init_$RepresentationID$.mp4" media="seg_$RepresentationID$_$Number$.m4s" startNumber="1"/>
      <Representation id="a_zh" bandwidth="128000" codecs="mp4a.40.2"/>
    </AdaptationSet>
    <AdaptationSet mimeType="text/vtt" contentType="text" lang="zh">
      <Representation id="sub_zh" bandwidth="2000">
        <BaseURL>sub_zh.vtt</BaseURL>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;

    let mut routes = HashMap::new();
    routes.insert("/stream.mpd".into(), mpd.as_bytes().to_vec());
    // Distinct fill bytes per variant so we verify the exact chosen variant was fetched & muxed!
    routes.insert("/init_v1080.mp4".into(), make_fmp4_init(1));
    routes.insert("/seg_v1080_1.m4s".into(), make_fmp4_seg(1, 1, 0x10, 512));
    routes.insert("/seg_v1080_2.m4s".into(), make_fmp4_seg(1, 2, 0x10, 512));
    routes.insert("/init_v720.mp4".into(), make_fmp4_init(1));
    routes.insert("/seg_v720_1.m4s".into(), make_fmp4_seg(1, 1, 0x72, 512));
    routes.insert("/seg_v720_2.m4s".into(), make_fmp4_seg(1, 2, 0x72, 512));
    routes.insert("/init_a_en.mp4".into(), make_fmp4_init(1));
    routes.insert("/seg_a_en_1.m4s".into(), make_fmp4_seg(1, 1, 0xE1, 256));
    routes.insert("/seg_a_en_2.m4s".into(), make_fmp4_seg(1, 2, 0xE1, 256));
    routes.insert("/init_a_zh.mp4".into(), make_fmp4_init(1));
    routes.insert("/seg_a_zh_1.m4s".into(), make_fmp4_seg(1, 1, 0xA9, 256));
    routes.insert("/seg_a_zh_2.m4s".into(), make_fmp4_seg(1, 2, 0xA9, 256));
    routes.insert("/sub_zh.vtt".into(), b"WEBVTT\n\n00:00.000 --> 00:05.000\nHello\n".to_vec());

    let base = spawn_static_media_server(routes).await;
    let mut ws = connect_ws(addr, token).await;

    // 1. ProbeMedia returns full Media Variants (sorted highest first), audio tracks, subtitle track, and DRM=false.
    let probed = send_req(
        &mut ws,
        1,
        MessageBody::ProbeMedia {
            manifest_url: format!("{base}/stream.mpd"),
            headers: HashMap::new(),
            page_title: Some("Demo Movie".into()),
        },
    )
    .await;
    let MessageBody::MediaProbeResult { result } = probed.body else {
        panic!("expected MediaProbeResult, got {:?}", probed.body);
    };
    assert_eq!(result.protocol, "DASH");
    assert_eq!(result.suggested_title, "Demo Movie.mp4");
    assert!(!result.is_drm_protected);
    assert_eq!(result.video_variants.len(), 2);
    assert_eq!(result.video_variants[0].id, "v1080");
    assert_eq!(result.video_variants[1].id, "v720");
    assert!(result.video_variants[1].estimated_bytes.unwrap() > 0);
    assert_eq!(result.audio_tracks.len(), 2);
    assert_eq!(result.subtitle_tracks.len(), 1);
    assert_eq!(result.subtitle_tracks[0].id, "sub_zh");

    // 2. Download user-chosen 720p + zh audio (NOT default 1080p + en).
    let dec = send_req(
        &mut ws,
        2,
        MessageBody::DownloadMedia {
            manifest_url: format!("{base}/stream.mpd"),
            filename: Some("chosen_720p_zh.mp4".into()),
            headers: HashMap::new(),
            remux_backend: RemuxBackendPreference::Native,
            selection: Some(MediaSelectionDto {
                video_id: Some("v720".into()),
                audio_id: Some("a_zh".into()),
                subtitle_id: None,
                audio_only: false,
                subtitle_attachments: None,
                ..Default::default()
            }),
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        task_id: Some(tid), ..
    } = dec.body
    else {
        panic!("expected task_id");
    };

    wait_for_tasks_completed(&mut ws, &[tid], Duration::from_secs(10)).await;
    let out_file = dir.join("Video").join("chosen_720p_zh.mp4");
    let boxes = parse_boxes(&std::fs::read(&out_file).unwrap()).unwrap();
    let mdat_fills: Vec<u8> = boxes
        .iter()
        .filter(|b| &b.box_type == b"mdat")
        .map(|b| b.payload[0])
        .collect();
    assert!(mdat_fills.contains(&0x72), "must contain chosen v720 payload");
    assert!(mdat_fills.contains(&0xA9), "must contain chosen a_zh payload");
    assert!(!mdat_fills.contains(&0x10), "must not contain unselected v1080 payload");
    assert!(!mdat_fills.contains(&0xE1), "must not contain unselected a_en payload");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn detects_and_rejects_drm_protected_hls_and_dash_streams() {
    let dir = temp_test_dir("t13_drm");
    let token = "tok_t13_drm";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let drm_hls = "#EXTM3U\n\
#EXT-X-TARGETDURATION:6\n\
#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://fairplay.example/key\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n\
#EXTINF:6.0,\n\
seg0.ts\n\
#EXT-X-ENDLIST\n";

    let drm_mpd = r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/>
      <Representation id="v1" bandwidth="3000000" width="1920" height="1080">
        <BaseURL>enc.mp4</BaseURL>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;

    let mut routes = HashMap::new();
    routes.insert("/drm.m3u8".into(), drm_hls.as_bytes().to_vec());
    routes.insert("/drm.mpd".into(), drm_mpd.as_bytes().to_vec());
    let base = spawn_static_media_server(routes).await;

    let mut ws = connect_ws(addr, token).await;

    // 1. HLS SAMPLE-AES probe flags DRM.
    let p_hls = send_req(
        &mut ws,
        1,
        MessageBody::ProbeMedia {
            manifest_url: format!("{base}/drm.m3u8"),
            headers: HashMap::new(),
            page_title: None,
        },
    )
    .await;
    let MessageBody::MediaProbeResult { result: r_hls } = p_hls.body else {
        panic!("expected HLS probe result");
    };
    assert!(r_hls.is_drm_protected);
    assert!(r_hls.drm_message.is_some());

    // 2. DASH Widevine probe flags DRM with "Widevine".
    let p_dash = send_req(
        &mut ws,
        2,
        MessageBody::ProbeMedia {
            manifest_url: format!("{base}/drm.mpd"),
            headers: HashMap::new(),
            page_title: None,
        },
    )
    .await;
    let MessageBody::MediaProbeResult { result: r_dash } = p_dash.body else {
        panic!("expected DASH probe result");
    };
    assert!(r_dash.is_drm_protected);
    assert!(r_dash.drm_systems.iter().any(|s| s == "Widevine"));

    // 3. Attempting to download DRM DASH fails cleanly with DRM error (never attempts bypass).
    let dec = send_req(
        &mut ws,
        3,
        MessageBody::DownloadMedia {
            manifest_url: format!("{base}/drm.mpd"),
            filename: Some("should_fail_drm.mp4".into()),
            headers: HashMap::new(),
            remux_backend: RemuxBackendPreference::Auto,
            selection: None,
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        task_id: Some(tid), ..
    } = dec.body
    else {
        panic!("expected task_id");
    };

    let final_status = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id, status, ..
            } = env.body
            {
                if task_id == tid && status.starts_with("failed:") {
                    return status;
                }
            }
        }
        panic!("WS closed before DRM failure status");
    })
    .await
    .expect("timed out waiting for DRM rejection");
    assert!(
        final_status.to_ascii_lowercase().contains("drm"),
        "expected DRM failure message, got: {final_status}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
