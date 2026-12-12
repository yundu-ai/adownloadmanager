//! End-to-end tests for manifestless paired video + audio split-stream downloads and pure-Rust remux.

use adm_media::{
    inspect_mp4_tracks, MediaDownloadOptions, MediaDownloader, Mp4Box, RemuxBackend,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn serialize_boxes(boxes: &[Mp4Box]) -> Vec<u8> {
    let mut out = Vec::new();
    for b in boxes {
        out.extend_from_slice(&b.serialize());
    }
    out
}

fn make_hdlr(handler: &[u8; 4]) -> Mp4Box {
    let mut p = vec![0u8; 25];
    p[8..12].copy_from_slice(handler);
    Mp4Box::new(*b"hdlr", p)
}

fn make_mdhd(timescale: u32, duration: u32) -> Mp4Box {
    let mut p = vec![0u8; 24];
    p[12..16].copy_from_slice(&timescale.to_be_bytes());
    p[16..20].copy_from_slice(&duration.to_be_bytes());
    Mp4Box::new(*b"mdhd", p)
}

fn make_fmp4(handler: &[u8; 4], timescale: u32, payload_fills: &[u8]) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5mp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd_p[16..20].copy_from_slice(&10_000u32.to_be_bytes());
    mvhd_p[96..100].copy_from_slice(&2u32.to_be_bytes());
    let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&1u32.to_be_bytes());
    let tkhd = Mp4Box::new(*b"tkhd", tkhd_p);
    let mdia = Mp4Box::new(
        *b"mdia",
        serialize_boxes(&[make_mdhd(timescale, timescale * 10), make_hdlr(handler)]),
    );
    let trak = Mp4Box::new(*b"trak", serialize_boxes(&[tkhd, mdia]));

    let mut mehd_p = vec![0u8; 8];
    mehd_p[4..8].copy_from_slice(&10_000u32.to_be_bytes());
    let mut trex_p = vec![0u8; 24];
    trex_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
    let mvex = Mp4Box::new(
        *b"mvex",
        serialize_boxes(&[Mp4Box::new(*b"mehd", mehd_p), Mp4Box::new(*b"trex", trex_p)]),
    );
    let moov = Mp4Box::new(*b"moov", serialize_boxes(&[mvhd, trak, mvex]));

    let mut out = serialize_boxes(&[ftyp, moov]);
    for (idx, &fill) in payload_fills.iter().enumerate() {
        let mut mfhd_p = vec![0u8; 8];
        mfhd_p[4..8].copy_from_slice(&((idx + 1) as u32).to_be_bytes());
        let mut tfhd_p = vec![0u8; 8];
        tfhd_p[1] = 0x02;
        tfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        let mut tfdt_p = vec![0u8; 12];
        tfdt_p[0] = 1;
        let t = (idx as u64) * (timescale as u64) * 5;
        tfdt_p[4..12].copy_from_slice(&t.to_be_bytes());
        let traf = Mp4Box::new(
            *b"traf",
            serialize_boxes(&[Mp4Box::new(*b"tfhd", tfhd_p), Mp4Box::new(*b"tfdt", tfdt_p)]),
        );
        let moof = Mp4Box::new(
            *b"moof",
            serialize_boxes(&[Mp4Box::new(*b"mfhd", mfhd_p), traf]),
        );
        let mdat = Mp4Box::new(*b"mdat", vec![fill; 16 * 1024]);
        out.extend_from_slice(&moof.serialize());
        out.extend_from_slice(&mdat.serialize());
    }
    out
}

fn make_regular_mp4(handler: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"isom\x00\x00\x02\x00isommp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd_p[16..20].copy_from_slice(&8000u32.to_be_bytes());
    mvhd_p[96..100].copy_from_slice(&2u32.to_be_bytes());
    let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&1u32.to_be_bytes());
    tkhd_p[20..24].copy_from_slice(&8000u32.to_be_bytes());
    let tkhd = Mp4Box::new(*b"tkhd", tkhd_p);

    let build_moov = |off: u32| {
        let mut stco_p = vec![0u8; 12];
        stco_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        stco_p[8..12].copy_from_slice(&off.to_be_bytes());
        let stbl = Mp4Box::new(*b"stbl", Mp4Box::new(*b"stco", stco_p).serialize());
        let minf = Mp4Box::new(*b"minf", stbl.serialize());
        let mdia = Mp4Box::new(
            *b"mdia",
            serialize_boxes(&[make_mdhd(1000, 8000), make_hdlr(handler), minf]),
        );
        let trak = Mp4Box::new(*b"trak", serialize_boxes(&[tkhd.clone(), mdia]));
        Mp4Box::new(*b"moov", serialize_boxes(&[mvhd.clone(), trak]))
    };

    let ftyp_b = ftyp.serialize();
    let est = build_moov(0).serialize();
    let mdat_off = (ftyp_b.len() + est.len() + 8) as u32;
    [
        ftyp_b,
        build_moov(mdat_off).serialize(),
        Mp4Box::new(*b"mdat", payload.to_vec()).serialize(),
    ]
    .concat()
}

async fn spawn_range_server(
    routes: HashMap<String, Vec<u8>>,
) -> (String, Arc<Mutex<Vec<(String, String)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);
    let seen_headers: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let seen_srv = seen_headers.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let routes = routes.clone();
            let seen_srv = seen_srv.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first = req.lines().next().unwrap_or("");
                let mut parts = first.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
                for line in req.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("x-audio-token") {
                            seen_srv
                                .lock()
                                .unwrap()
                                .push((path.to_string(), v.trim().to_string()));
                        }
                    }
                }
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
                let mut range: Option<(usize, usize)> = None;
                for line in req.lines() {
                    if let Some(rest) = line
                        .strip_prefix("range: bytes=")
                        .or_else(|| line.strip_prefix("Range: bytes="))
                    {
                        if let Some((s, e)) = rest.trim().split_once('-') {
                            let start = s.parse::<usize>().unwrap_or(0);
                            let end = if e.is_empty() {
                                total - 1
                            } else {
                                e.parse::<usize>().unwrap_or(total - 1).min(total - 1)
                            };
                            range = Some((start, end));
                        }
                    }
                }
                let (s, e, status) = match range {
                    Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                    None => (0, total - 1, "HTTP/1.1 200 OK"),
                };
                let slice = &body[s..=e];
                let hdr = format!(
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {s}-{e}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(slice).await;
            });
        }
    });

    (format!("http://{addr}"), seen_headers)
}

#[tokio::test]
async fn downloads_and_remuxes_paired_fmp4_and_regular_mp4_without_ffmpeg() {
    let douyin_video = make_fmp4(b"vide", 1000, &[0xAA, 0xAB]);
    let douyin_audio = make_fmp4(b"soun", 48_000, &[0xBA, 0xBB, 0xBC]);
    let already_muxed = adm_media::mux_fmp4_tracks(&douyin_video, &douyin_audio).unwrap();
    let reddit_video = make_regular_mp4(b"vide", &vec![0x33; 12_000]);
    let reddit_audio = make_regular_mp4(b"soun", &vec![0x44; 8_000]);

    let mut routes = HashMap::new();
    routes.insert("/media-video-avc1/".into(), douyin_video);
    routes.insert("/media-audio-und-mp4a/".into(), douyin_audio);
    routes.insert("/already-muxed.mp4".into(), already_muxed.clone());
    routes.insert("/DASH_720.mp4".into(), reddit_video);
    routes.insert("/DASH_AUDIO_128.mp4".into(), reddit_audio);

    let (base, seen_headers) = spawn_range_server(routes).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let downloader = MediaDownloader::new(client);

    let tmp = std::env::temp_dir().join(format!("adm_paired_e2e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // 1. Douyin-style fragmented fMP4 video + audio with dedicated audio header
    let out_fmp4 = tmp.join("douyin_merged.mp4");
    let mut opts = MediaDownloadOptions::simple(format!("{base}/media-video-avc1/"), out_fmp4.clone());
    opts.remux_backend = RemuxBackend::NativePureRust;
    opts.paired_audio_url = Some(format!("{base}/media-audio-und-mp4a/"));
    opts.paired_audio_headers
        .insert("X-Audio-Token".into(), "aud-secret-1".into());
    let summary = downloader.download(opts).await.unwrap();
    assert_eq!(summary.protocol, "PAIRED");
    assert_eq!(summary.remux_backend, "native-pure-rust-fmp4");
    let tracks = inspect_mp4_tracks(&out_fmp4).unwrap();
    assert!(tracks.has_video && tracks.has_audio && tracks.is_fragmented);
    assert!(seen_headers
        .lock()
        .unwrap()
        .iter()
        .any(|(p, v)| p == "/media-audio-und-mp4a/" && v == "aud-secret-1"));

    // 2. Reddit-style regular non-fragmented MP4 + M4A
    let out_reg = tmp.join("reddit_merged.mp4");
    let mut opts_reg = MediaDownloadOptions::simple(format!("{base}/DASH_720.mp4"), out_reg.clone());
    opts_reg.remux_backend = RemuxBackend::NativePureRust;
    opts_reg.paired_audio_url = Some(format!("{base}/DASH_AUDIO_128.mp4"));
    let sum_reg = downloader.download(opts_reg).await.unwrap();
    assert_eq!(sum_reg.protocol, "PAIRED");
    assert_eq!(sum_reg.remux_backend, "native-pure-rust-fmp4");
    let reg_tracks = inspect_mp4_tracks(&out_reg).unwrap();
    assert!(reg_tracks.has_video && reg_tracks.has_audio && !reg_tracks.is_fragmented);

    // 3. Zero-false-positive guard: video already carries audio -> preserved intact without re-muxing
    let out_intact = tmp.join("already_has_audio.mp4");
    let mut opts_intact =
        MediaDownloadOptions::simple(format!("{base}/already-muxed.mp4"), out_intact.clone());
    opts_intact.remux_backend = RemuxBackend::NativePureRust;
    opts_intact.paired_audio_url = Some(format!("{base}/media-audio-und-mp4a/"));
    let sum_intact = downloader.download(opts_intact).await.unwrap();
    assert_eq!(sum_intact.remux_backend, "native-fmp4-copy");
    assert_eq!(std::fs::read(&out_intact).unwrap(), already_muxed);

    let _ = std::fs::remove_dir_all(&tmp);
}
