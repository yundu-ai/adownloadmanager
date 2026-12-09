use adm_media::{parse_boxes, MediaDownloadOptions, MediaDownloader, Mp4Box, RemuxBackend};
use std::collections::HashMap;
use std::sync::Arc;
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

fn make_fmp4_seg(track_id: u32, seq: u32, fill: u8) -> Vec<u8> {
    let mut mfhd_p = vec![0u8; 8];
    mfhd_p[4..8].copy_from_slice(&seq.to_be_bytes());
    let mut tfhd_p = vec![0u8; 8];
    tfhd_p[4..8].copy_from_slice(&track_id.to_be_bytes());
    let traf = Mp4Box::new(*b"traf", Mp4Box::new(*b"tfhd", tfhd_p).serialize());
    let mut moof_p = Vec::new();
    moof_p.extend_from_slice(&Mp4Box::new(*b"mfhd", mfhd_p).serialize());
    moof_p.extend_from_slice(&traf.serialize());
    let moof = Mp4Box::new(*b"moof", moof_p);
    let mdat = Mp4Box::new(*b"mdat", vec![fill; 128]);
    let mut out = Vec::new();
    out.extend_from_slice(&moof.serialize());
    out.extend_from_slice(&mdat.serialize());
    out
}

async fn spawn_static_server(routes: HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                if let Some(body) = routes.get(path) {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(body).await;
                } else {
                    let _ = sock
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                }
                let _ = sock.shutdown().await;
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn end_to_end_dash_download_and_pure_rust_lossless_remux() {
    let mpd = r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD mediaPresentationDuration="PT8S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" duration="4000" initialization="/init_$RepresentationID$.mp4" media="/seg_$RepresentationID$_$Number$.m4s" startNumber="1"/>
      <Representation id="v1080" bandwidth="5000000" width="1920" height="1080"/>
    </AdaptationSet>
    <AdaptationSet mimeType="audio/mp4" contentType="audio">
      <SegmentTemplate timescale="1000" duration="4000" initialization="/init_$RepresentationID$.mp4" media="/seg_$RepresentationID$_$Number$.m4s" startNumber="1"/>
      <Representation id="a128" bandwidth="128000"/>
    </AdaptationSet>
  </Period>
</MPD>"#;

    let mut routes = HashMap::new();
    routes.insert("/stream.mpd".into(), mpd.as_bytes().to_vec());
    routes.insert("/init_v1080.mp4".into(), make_fmp4_init(1));
    routes.insert("/seg_v1080_1.m4s".into(), make_fmp4_seg(1, 1, 0x11));
    routes.insert("/seg_v1080_2.m4s".into(), make_fmp4_seg(1, 2, 0x22));
    routes.insert("/init_a128.mp4".into(), make_fmp4_init(1));
    routes.insert("/seg_a128_1.m4s".into(), make_fmp4_seg(1, 1, 0xA1));
    routes.insert("/seg_a128_2.m4s".into(), make_fmp4_seg(1, 2, 0xA2));

    let base = spawn_static_server(routes).await;
    let tmp = std::env::temp_dir().join(format!("adm_dash_out_{}.mp4", std::process::id()));

    let dl = MediaDownloader::new(reqwest::Client::new());
    let summary = dl
        .download(MediaDownloadOptions {
            manifest_url: format!("{base}/stream.mpd"),
            output_path: tmp.clone(),
            concurrency: 4,
            remux_backend: RemuxBackend::NativePureRust,
            headers: Default::default(),
            max_segment_retries: 2,
            global_limiter: None,
            task_limiter: None,
        })
        .await
        .unwrap();

    assert_eq!(summary.protocol, "DASH");
    assert_eq!(summary.remux_backend, "native-pure-rust-fmp4");
    assert_eq!(summary.segments_downloaded, 6); // 2 init + 4 media chunks

    let bytes = std::fs::read(&tmp).unwrap();
    let boxes = parse_boxes(&bytes).unwrap();
    // ftyp + moov + 4 interleaved (moof, mdat) pairs = 10 top-level boxes
    assert_eq!(boxes.len(), 10);
    assert_eq!(&boxes[0].box_type, b"ftyp");
    assert_eq!(&boxes[1].box_type, b"moov");
    assert_eq!(boxes[3].payload, vec![0x11; 128]);
    assert_eq!(boxes[5].payload, vec![0xA1; 128]);
    assert_eq!(boxes[7].payload, vec![0x22; 128]);
    assert_eq!(boxes[9].payload, vec![0xA2; 128]);

    let _ = std::fs::remove_file(&tmp);
}
