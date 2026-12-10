use adm_media::{
    build_sidx_v0_box, default_media_work_dir, parse_boxes, MediaDownloadOptions, MediaDownloader,
    Mp4Box, RemuxBackend,
};
use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
use reqwest::Client;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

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

fn encrypt_aes128(plain: &[u8], key: &[u8; 16], seq: u64) -> Vec<u8> {
    let mut iv = [0u8; 16];
    iv[8..16].copy_from_slice(&seq.to_be_bytes());
    let mut buf = vec![0u8; plain.len() + 16];
    buf[..plain.len()].copy_from_slice(plain);
    cbc::Encryptor::<aes::Aes128>::new(key.into(), &iv.into())
        .encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len())
        .unwrap()
        .to_vec()
}

async fn spawn_counting_range_media_server(
    routes: HashMap<String, Vec<u8>>,
    fail_path_once: Option<String>,
) -> (String, Arc<Mutex<HashMap<String, usize>>>, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);
    let counts = Arc::new(Mutex::new(HashMap::<String, usize>::new()));
    let fail_enabled = Arc::new(AtomicBool::new(fail_path_once.is_some()));
    let fail_path = Arc::new(fail_path_once);

    let srv_counts = counts.clone();
    let srv_fail = fail_enabled.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            let counts = srv_counts.clone();
            let fail_flag = srv_fail.clone();
            let fail_p = fail_path.clone();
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

                let mut range_hdr: Option<(u64, u64)> = None;
                for line in req.lines() {
                    if let Some(rest) = line
                        .strip_prefix("range: bytes=")
                        .or_else(|| line.strip_prefix("Range: bytes="))
                    {
                        if let Some((s, e)) = rest.trim().split_once('-') {
                            if let (Ok(st), Ok(en)) = (s.parse::<u64>(), e.parse::<u64>()) {
                                range_hdr = Some((st, en));
                            }
                        }
                    }
                }

                let count_key = match range_hdr {
                    Some((s, e)) => format!("{path}@{s}-{e}"),
                    None => path.clone(),
                };
                *counts.lock().unwrap().entry(count_key).or_insert(0) += 1;

                if fail_flag.load(Ordering::SeqCst)
                    && fail_p.as_deref() == Some(path.as_str())
                {
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    let _ = sock.shutdown().await;
                    return;
                }

                if let Some(body) = routes.get(&path) {
                    if let Some((s, e)) = range_hdr {
                        let end = (e as usize).min(body.len().saturating_sub(1));
                        let slice = &body[s as usize..=end];
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {s}-{end}/{}\r\nConnection: close\r\n\r\n",
                            slice.len(),
                            body.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        let _ = sock.write_all(slice).await;
                    } else {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        let _ = sock.write_all(body).await;
                    }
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

    (format!("http://{addr}"), counts, fail_enabled)
}

#[tokio::test]
async fn hls_aes128_disk_resume_skips_completed_fragments_and_cleans_work_dir() {
    let key = [0x5Au8; 16];
    let init = make_fmp4_init(1);
    let seg0 = make_fmp4_seg(1, 1, 0x11, 2048);
    let seg1 = make_fmp4_seg(1, 2, 0x22, 2048);
    let seg2 = make_fmp4_seg(1, 3, 0x33, 2048);

    let m3u8 = "#EXTM3U\n\
#EXT-X-VERSION:7\n\
#EXT-X-TARGETDURATION:4\n\
#EXT-X-MEDIA-SEQUENCE:0\n\
#EXT-X-MAP:URI=\"init.mp4\"\n\
#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n\
#EXTINF:4.0,\n\
seg0.m4s\n\
#EXTINF:4.0,\n\
seg1.m4s\n\
#EXTINF:4.0,\n\
seg2.m4s\n\
#EXT-X-ENDLIST\n";

    let mut routes = HashMap::new();
    routes.insert("/index.m3u8".into(), m3u8.as_bytes().to_vec());
    routes.insert("/init.mp4".into(), init);
    routes.insert("/key.bin".into(), key.to_vec());
    routes.insert("/seg0.m4s".into(), encrypt_aes128(&seg0, &key, 0));
    routes.insert("/seg1.m4s".into(), encrypt_aes128(&seg1, &key, 1));
    routes.insert("/seg2.m4s".into(), encrypt_aes128(&seg2, &key, 2));

    // Fail seg2 on run 1 so seg0 & seg1 persist to disk and run 1 aborts.
    let (base, counts, fail_enabled) =
        spawn_counting_range_media_server(routes, Some("/seg2.m4s".into())).await;

    let tmp_dir = std::env::temp_dir().join(format!("adm_t12_hls_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_path = tmp_dir.join("movie.mp4");
    let work_dir = default_media_work_dir(&out_path);

    let downloader = MediaDownloader::new(Client::new());
    let mut opts = MediaDownloadOptions::simple(format!("{base}/index.m3u8"), out_path.clone());
    opts.concurrency = 1; // deterministic order: init -> seg0 -> seg1 -> fail seg2
    opts.max_segment_retries = 0;
    opts.remux_backend = RemuxBackend::NativePureRust;

    assert!(downloader.download(opts.clone()).await.is_err());
    assert!(work_dir.join("index.json").exists(), "work_dir must persist across interruption");
    assert!(work_dir.join("v_000000.frag").exists());
    assert!(work_dir.join("v_000001.frag").exists());
    assert!(!out_path.exists(), "incomplete media must not publish final output");

    // Resume on run 2 with seg2 now succeeding -> init, seg0, seg1 must NOT be requested again!
    fail_enabled.store(false, Ordering::SeqCst);
    let summary = downloader.download(opts).await.unwrap();
    assert_eq!(summary.protocol, "HLS");
    assert!(out_path.exists());
    assert!(!work_dir.exists(), "work_dir must be cleaned up after atomic finalization");

    let req_counts = counts.lock().unwrap().clone();
    assert_eq!(req_counts.get("/init.mp4"), Some(&1), "init must not be re-fetched");
    assert_eq!(req_counts.get("/seg0.m4s"), Some(&1), "seg0 must not be re-fetched");
    assert_eq!(req_counts.get("/seg1.m4s"), Some(&1), "seg1 must not be re-fetched");

    let boxes = parse_boxes(&std::fs::read(&out_path).unwrap()).unwrap();
    assert_eq!(boxes.iter().filter(|b| &b.box_type == b"moof").count(), 3);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn dash_segment_base_with_sidx_downloads_ranges_and_remuxes_losslessly() {
    // Build single-file fMP4 video (ftyp+moov + sidx + 2*(moof+mdat)) and audio (same layout).
    let v_init = make_fmp4_init(1);
    let v_s0 = make_fmp4_seg(1, 1, 0xAA, 1500);
    let v_s1 = make_fmp4_seg(1, 2, 0xAB, 1800);
    let v_sidx = build_sidx_v0_box(1, 1000, &[v_s0.len() as u32, v_s1.len() as u32]);
    let v_init_end = v_init.len() - 1;
    let v_sidx_start = v_init.len();
    let v_sidx_end = v_sidx_start + v_sidx.len() - 1;
    let mut video_file = Vec::new();
    video_file.extend_from_slice(&v_init);
    video_file.extend_from_slice(&v_sidx);
    video_file.extend_from_slice(&v_s0);
    video_file.extend_from_slice(&v_s1);

    let a_init = make_fmp4_init(1);
    let a_s0 = make_fmp4_seg(1, 1, 0xBB, 700);
    let a_s1 = make_fmp4_seg(1, 2, 0xBC, 900);
    let a_sidx = build_sidx_v0_box(1, 48000, &[a_s0.len() as u32, a_s1.len() as u32]);
    let a_init_end = a_init.len() - 1;
    let a_sidx_start = a_init.len();
    let a_sidx_end = a_sidx_start + a_sidx.len() - 1;
    let mut audio_file = Vec::new();
    audio_file.extend_from_slice(&a_init);
    audio_file.extend_from_slice(&a_sidx);
    audio_file.extend_from_slice(&a_s0);
    audio_file.extend_from_slice(&a_s1);

    let mpd = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD mediaPresentationDuration="PT8S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <Representation id="v1080" bandwidth="4000000" width="1920" height="1080" codecs="avc1.640028">
        <BaseURL>video.mp4</BaseURL>
        <SegmentBase indexRange="{v_sidx_start}-{v_sidx_end}">
          <Initialization range="0-{v_init_end}"/>
        </SegmentBase>
      </Representation>
    </AdaptationSet>
    <AdaptationSet mimeType="audio/mp4" contentType="audio" lang="en">
      <Representation id="a128" bandwidth="128000" codecs="mp4a.40.2">
        <BaseURL>audio.mp4</BaseURL>
        <SegmentBase indexRange="{a_sidx_start}-{a_sidx_end}">
          <Initialization range="0-{a_init_end}"/>
        </SegmentBase>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>"#
    );

    let mut routes = HashMap::new();
    routes.insert("/stream.mpd".into(), mpd.into_bytes());
    routes.insert("/video.mp4".into(), video_file);
    routes.insert("/audio.mp4".into(), audio_file);

    let (base, counts, _) = spawn_counting_range_media_server(routes, None).await;
    let tmp_dir = std::env::temp_dir().join(format!("adm_t12_dash_sb_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_path = tmp_dir.join("segment_base_out.mp4");

    let downloader = MediaDownloader::new(Client::new());
    let mut opts = MediaDownloadOptions::simple(format!("{base}/stream.mpd"), out_path.clone());
    opts.concurrency = 2;
    opts.remux_backend = RemuxBackend::NativePureRust;

    let summary = downloader.download(opts).await.unwrap();
    assert_eq!(summary.protocol, "DASH");
    assert_eq!(summary.remux_backend, "native-pure-rust-fmp4");
    assert!(out_path.exists());
    assert!(!default_media_work_dir(&out_path).exists());

    // Confirm subsegment byte-range requests were actually made (not single full-file GET).
    let req_counts = counts.lock().unwrap().clone();
    assert!(
        req_counts.keys().any(|k| k.starts_with("/video.mp4@")),
        "SegmentBase must issue Range requests, got {req_counts:?}"
    );
    assert!(
        !req_counts.contains_key("/video.mp4"),
        "SegmentBase should not download un-ranged full file when sidx succeeds"
    );

    let muxed = std::fs::read(&out_path).unwrap();
    let boxes = parse_boxes(&muxed).unwrap();
    assert_eq!(boxes[0].box_type, *b"ftyp");
    assert_eq!(boxes[1].box_type, *b"moov");
    assert_eq!(
        boxes.iter().filter(|b| &b.box_type == b"moof").count(),
        4,
        "2 video + 2 audio fMP4 fragments expected"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
