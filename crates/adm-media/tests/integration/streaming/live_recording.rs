use adm_core::DownloadControl;
use adm_media::{
    convert_ts_file_to_mp4, mux_fmp4_files, parse_boxes, MediaDownloadOptions, MediaDownloader,
    MediaProgressEvent, Mp4Box, RemuxBackend,
};
use reqwest::Client;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio::time::{timeout, Duration};

fn make_fmp4_init(track_id: u32) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5mp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[96..100].copy_from_slice(&(track_id + 1).to_be_bytes());
    let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&track_id.to_be_bytes());
    let trak = Mp4Box::new(*b"trak", Mp4Box::new(*b"tkhd", tkhd_p).serialize());

    let mut trex_p = vec![0u8; 24];
    trex_p[4..8].copy_from_slice(&track_id.to_be_bytes());
    trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
    let mvex = Mp4Box::new(*b"mvex", Mp4Box::new(*b"trex", trex_p).serialize());

    let mut moov_p = Vec::new();
    for b in [mvhd, trak, mvex] {
        moov_p.extend_from_slice(&b.serialize());
    }
    let moov = Mp4Box::new(*b"moov", moov_p);

    let mut out = Vec::new();
    out.extend_from_slice(&ftyp.serialize());
    out.extend_from_slice(&moov.serialize());
    out
}

fn make_fmp4_seg(track_id: u32, seq: u32, fill: u8, payload_len: usize) -> Vec<u8> {
    let mut mfhd_p = vec![0u8; 8];
    mfhd_p[4..8].copy_from_slice(&seq.to_be_bytes());
    let mut tfhd_p = vec![0u8; 8];
    tfhd_p[4..8].copy_from_slice(&track_id.to_be_bytes());
    let traf = Mp4Box::new(*b"traf", Mp4Box::new(*b"tfhd", tfhd_p).serialize());
    let mut moof_p = Vec::new();
    moof_p.extend_from_slice(&Mp4Box::new(*b"mfhd", mfhd_p).serialize());
    moof_p.extend_from_slice(&traf.serialize());
    let moof = Mp4Box::new(*b"moof", moof_p);
    let mdat = Mp4Box::new(*b"mdat", vec![fill; payload_len]);
    let mut out = Vec::new();
    out.extend_from_slice(&moof.serialize());
    out.extend_from_slice(&mdat.serialize());
    out
}

/// Spawn a live mock HTTP server where a playlist/MPD route evolves dynamically on every fetch.
async fn spawn_dynamic_media_server<F>(
    dynamic_manifest_path: &'static str,
    manifest_builder: F,
    static_routes: HashMap<String, Vec<u8>>,
) -> (String, Arc<AtomicUsize>, Arc<Mutex<HashMap<String, usize>>>)
where
    F: Fn(usize) -> String + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let poll_count = Arc::new(AtomicUsize::new(0));
    let req_counts = Arc::new(Mutex::new(HashMap::<String, usize>::new()));
    let builder = Arc::new(manifest_builder);
    let routes = Arc::new(static_routes);

    let srv_polls = poll_count.clone();
    let srv_counts = req_counts.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let polls = srv_polls.clone();
            let counts = srv_counts.clone();
            let builder = builder.clone();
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
                    .unwrap_or("/")
                    .to_string();

                *counts.lock().unwrap().entry(path.clone()).or_insert(0) += 1;

                let body_opt = if path == dynamic_manifest_path {
                    let round = polls.fetch_add(1, Ordering::SeqCst);
                    Some(builder(round).into_bytes())
                } else {
                    routes.get(&path).cloned()
                };

                if let Some(body) = body_opt {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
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

    (format!("http://{addr}"), poll_count, req_counts)
}

#[tokio::test]
async fn live_hls_probe_incremental_recording_and_stop_and_save() {
    let mut routes = HashMap::new();
    routes.insert("/init.mp4".into(), make_fmp4_init(1));
    for i in 0..10u32 {
        routes.insert(
            format!("/seg_{i}.m4s"),
            make_fmp4_seg(1, i + 1, 0x20 + i as u8, 512),
        );
    }

    // Sliding 2-segment live window advancing one segment per playlist refresh (no #EXT-X-ENDLIST).
    let (base, _polls, req_counts) = spawn_dynamic_media_server(
        "/live.m3u8",
        |round| {
            let start = round.min(7);
            format!(
                "#EXTM3U\n\
#EXT-X-VERSION:7\n\
#EXT-X-TARGETDURATION:2\n\
#EXT-X-MEDIA-SEQUENCE:{start}\n\
#EXT-X-MAP:URI=\"init.mp4\"\n\
#EXTINF:2.0,\n\
seg_{start}.m4s\n\
#EXTINF:2.0,\n\
seg_{}.m4s\n",
                start + 1
            )
        },
        routes,
    )
    .await;

    let dl = MediaDownloader::new(Client::new());
    let manifest_url = format!("{base}/live.m3u8");

    // 1. Probe detects live HLS stream (`is_live == true`, `duration_secs == None`).
    let report = dl
        .probe_manifest(&manifest_url, &HashMap::new())
        .await
        .unwrap();
    assert_eq!(report.protocol, "HLS");
    assert!(report.is_live);
    assert!(report.duration_secs.is_none());

    // 2. Start live recording and stop_and_save after >= 4 segments across multiple polls.
    let tmp = std::env::temp_dir().join(format!("adm_v2_06_live_hls_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let out_path = tmp.join("live_hls.mp4");

    let mut opts = MediaDownloadOptions::simple(manifest_url, out_path.clone());
    opts.remux_backend = RemuxBackend::NativePureRust;
    opts.live_poll_interval_override_ms = Some(40);

    let control = DownloadControl::new(None);
    let (tx, mut rx) = broadcast::channel::<MediaProgressEvent>(64);

    let ctrl_trigger = control.clone();
    let watcher = tokio::spawn(async move {
        let mut saw_recording = false;
        let mut max_dur = 0u64;
        while let Ok(ev) = rx.recv().await {
            if ev.stage == "recording" {
                saw_recording = true;
                assert!(ev.is_live_recording);
                max_dur = max_dur.max(ev.recorded_duration_secs);
                if ev.downloaded_segments >= 4 {
                    ctrl_trigger.stop_and_save();
                }
            }
        }
        (saw_recording, max_dur)
    });

    let summary = timeout(
        Duration::from_secs(10),
        dl.download_with_control(opts.clone(), Some(control), Some(tx)),
    )
    .await
    .expect("live HLS recording timed out")
    .unwrap();

    let (saw_recording, max_dur) = watcher.await.unwrap();
    assert!(saw_recording, "must emit 'recording' progress events");
    assert!(max_dur >= 8, "expected >=8s recorded duration, got {max_dur}");
    assert!(summary.is_live_recording);
    assert!(summary.segments_downloaded >= 4);
    assert!(summary.recorded_duration_secs >= 8);
    assert!(out_path.exists());
    assert!(
        !opts.effective_work_dir().exists(),
        "temp work_dir must be cleaned up after save"
    );

    // Verify valid fMP4 output containing >=4 moof/mdat fragments and no duplicate segment fetches.
    let boxes = parse_boxes(&std::fs::read(&out_path).unwrap()).unwrap();
    assert_eq!(&boxes[0].box_type, b"ftyp");
    assert_eq!(&boxes[1].box_type, b"moov");
    assert!(boxes.iter().filter(|b| &b.box_type == b"moof").count() >= 4);

    let counts = req_counts.lock().unwrap().clone();
    assert_eq!(counts.get("/init.mp4"), Some(&1), "init fetched once");
    for (path, count) in counts {
        if path.starts_with("/seg_") {
            assert_eq!(count, 1, "segment {path} must not be fetched twice");
        }
    }

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn live_dynamic_dash_probe_recording_and_stop_and_save_muxes_av() {
    let mut routes = HashMap::new();
    routes.insert("/init_v.mp4".into(), make_fmp4_init(1));
    routes.insert("/init_a.mp4".into(), make_fmp4_init(1));
    for i in 1..=8u32 {
        routes.insert(
            format!("/v_{i}.m4s"),
            make_fmp4_seg(1, i, 0x50 + i as u8, 400),
        );
        routes.insert(
            format!("/a_{i}.m4s"),
            make_fmp4_seg(1, i, 0xA0 + i as u8, 200),
        );
    }

    let (base, _polls, _counts) = spawn_dynamic_media_server(
        "/live.mpd",
        |round| {
            let start = (round + 1).min(5);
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
      <Representation id="v720" bandwidth="2000000" width="1280" height="720"/>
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

    let dl = MediaDownloader::new(Client::new());
    let manifest_url = format!("{base}/live.mpd");

    let report = dl
        .probe_manifest(&manifest_url, &HashMap::new())
        .await
        .unwrap();
    assert_eq!(report.protocol, "DASH");
    assert!(report.is_live);
    assert!(report.duration_secs.is_none());

    let tmp = std::env::temp_dir().join(format!("adm_v2_06_live_dash_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let out_path = tmp.join("live_dash.mp4");

    let mut opts = MediaDownloadOptions::simple(manifest_url, out_path.clone());
    opts.remux_backend = RemuxBackend::NativePureRust;
    opts.live_poll_interval_override_ms = Some(40);

    let control = DownloadControl::new(None);
    let (tx, mut rx) = broadcast::channel::<MediaProgressEvent>(64);
    let ctrl_trigger = control.clone();
    tokio::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            if ev.stage == "recording" && ev.recorded_duration_secs >= 6 {
                ctrl_trigger.stop_and_save();
                break;
            }
        }
    });

    let summary = timeout(
        Duration::from_secs(10),
        dl.download_with_control(opts, Some(control), Some(tx)),
    )
    .await
    .expect("live DASH recording timed out")
    .unwrap();

    assert_eq!(summary.protocol, "DASH");
    assert_eq!(summary.remux_backend, "native-pure-rust-fmp4");
    assert!(summary.is_live_recording);
    assert!(summary.recorded_duration_secs >= 6);

    let boxes = parse_boxes(&std::fs::read(&out_path).unwrap()).unwrap();
    assert_eq!(&boxes[0].box_type, b"ftyp");
    assert_eq!(&boxes[1].box_type, b"moov");
    let fills: Vec<u8> = boxes
        .iter()
        .filter(|b| &b.box_type == b"mdat")
        .map(|b| b.payload[0])
        .collect();
    assert!(fills.iter().any(|&b| (0x50..0x60).contains(&b)), "missing video mdat");
    assert!(fills.iter().any(|&b| (0xA0..0xB0).contains(&b)), "missing audio mdat");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn live_recording_safety_caps_trigger_clean_save_and_cancel_discards_output() {
    let mut routes = HashMap::new();
    routes.insert("/init.mp4".into(), make_fmp4_init(1));
    for i in 0..20u32 {
        routes.insert(
            format!("/s_{i}.m4s"),
            make_fmp4_seg(1, i + 1, 0x70 + (i % 16) as u8, 1024),
        );
    }
    let (base, _, _) = spawn_dynamic_media_server(
        "/live.m3u8",
        |round| {
            let start = round.min(17);
            format!(
                "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:{start}\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:2.0,\ns_{start}.m4s\n#EXTINF:2.0,\ns_{}.m4s\n",
                start + 1
            )
        },
        routes,
    )
    .await;

    let dl = MediaDownloader::new(Client::new());
    let tmp = std::env::temp_dir().join(format!("adm_v2_06_caps_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // 1. Size cap triggers automatic clean stop & remux save.
    let out_bytes_cap = tmp.join("capped_bytes.mp4");
    let mut opts = MediaDownloadOptions::simple(format!("{base}/live.m3u8"), out_bytes_cap.clone());
    opts.remux_backend = RemuxBackend::NativePureRust;
    opts.live_poll_interval_override_ms = Some(30);
    opts.live_max_bytes = 2500; // init (~250B) + 2-3 segments (~1080B each)

    let summary = timeout(Duration::from_secs(10), dl.download(opts))
        .await
        .expect("byte-capped live recording timed out")
        .unwrap();
    assert!(summary.is_live_recording);
    assert!(out_bytes_cap.exists());
    let boxes = parse_boxes(&std::fs::read(&out_bytes_cap).unwrap()).unwrap();
    assert_eq!(&boxes[0].box_type, b"ftyp");

    // 2. Duration cap triggers automatic clean stop & remux save.
    let out_dur_cap = tmp.join("capped_dur.mp4");
    let mut opts_dur =
        MediaDownloadOptions::simple(format!("{base}/live.m3u8"), out_dur_cap.clone());
    opts_dur.remux_backend = RemuxBackend::NativePureRust;
    opts_dur.live_poll_interval_override_ms = Some(30);
    opts_dur.live_max_duration_secs = 4; // 2 segments * 2.0s

    let summary_dur = timeout(Duration::from_secs(10), dl.download(opts_dur))
        .await
        .expect("duration-capped live recording timed out")
        .unwrap();
    assert!(summary_dur.is_live_recording);
    assert_eq!(summary_dur.recorded_duration_secs, 4);
    assert!(out_dur_cap.exists());

    // 3. Explicit cancel() aborts immediately and does NOT create final output file.
    let out_cancelled = tmp.join("cancelled.mp4");
    let mut opts_cancel =
        MediaDownloadOptions::simple(format!("{base}/live.m3u8"), out_cancelled.clone());
    opts_cancel.remux_backend = RemuxBackend::NativePureRust;
    opts_cancel.live_poll_interval_override_ms = Some(40);
    let ctrl = DownloadControl::new(None);
    let (tx, mut rx) = broadcast::channel::<MediaProgressEvent>(32);
    let ctrl_c = ctrl.clone();
    tokio::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            if ev.downloaded_segments >= 1 {
                ctrl_c.cancel();
                break;
            }
        }
    });
    let err = timeout(
        Duration::from_secs(10),
        dl.download_with_control(opts_cancel, Some(ctrl), Some(tx)),
    )
    .await
    .expect("cancelled live recording timed out")
    .unwrap_err();
    assert!(
        err.to_string().to_ascii_lowercase().contains("cancelled"),
        "expected Cancelled error, got {err}"
    );
    assert!(!out_cancelled.exists(), "cancelled live recording must not publish final file");

    // 4. Smoke-verify public streaming file remux APIs work cleanly on disk files.
    let v_file = tmp.join("v.fmp4");
    let a_file = tmp.join("a.fmp4");
    let m_file = tmp.join("m.mp4");
    let mut v_bytes = make_fmp4_init(1);
    v_bytes.extend_from_slice(&make_fmp4_seg(1, 1, 0xCC, 2048));
    let mut a_bytes = make_fmp4_init(1);
    a_bytes.extend_from_slice(&make_fmp4_seg(1, 1, 0xDD, 1024));
    std::fs::write(&v_file, v_bytes).unwrap();
    std::fs::write(&a_file, a_bytes).unwrap();
    assert!(mux_fmp4_files(&v_file, &a_file, &m_file).unwrap() > 3000);
    assert!(convert_ts_file_to_mp4(&v_file, &tmp.join("bad.mp4")).is_err());

    let _ = std::fs::remove_dir_all(&tmp);
}
