use super::*;

fn make_synthetic_fmp4(track_id: u32, payload_bytes: &[u8]) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5mp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[96..100].copy_from_slice(&(track_id + 1).to_be_bytes());
    let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&track_id.to_be_bytes());
    let tkhd = Mp4Box::new(*b"tkhd", tkhd_p);
    let trak = Mp4Box::new(*b"trak", tkhd.serialize());

    let mut trex_p = vec![0u8; 24];
    trex_p[4..8].copy_from_slice(&track_id.to_be_bytes());
    trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
    let mvex = Mp4Box::new(*b"mvex", Mp4Box::new(*b"trex", trex_p).serialize());

    let moov = Mp4Box::new(*b"moov", serialize_children(&[mvhd, trak, mvex]));

    let mut out = serialize_children(&[ftyp, moov]);
    for (idx, &fill) in payload_bytes.iter().enumerate() {
        let seq = (idx + 1) as u32;
        let mut mfhd_p = vec![0u8; 8];
        mfhd_p[4..8].copy_from_slice(&seq.to_be_bytes());
        let mut tfhd_p = vec![0u8; 8];
        tfhd_p[4..8].copy_from_slice(&track_id.to_be_bytes());
        let traf = Mp4Box::new(*b"traf", Mp4Box::new(*b"tfhd", tfhd_p).serialize());
        let moof = Mp4Box::new(
            *b"moof",
            serialize_children(&[Mp4Box::new(*b"mfhd", mfhd_p), traf]),
        );
        let mdat = Mp4Box::new(*b"mdat", vec![fill; 64]);
        out.extend_from_slice(&moof.serialize());
        out.extend_from_slice(&mdat.serialize());
    }
    out
}

#[test]
fn lossless_fmp4_mux_merges_tracks_and_rewrites_track_ids() {
    let video = make_synthetic_fmp4(1, &[0xAA]);
    let audio = make_synthetic_fmp4(1, &[0xBB]);

    let muxed = mux_fmp4_tracks(&video, &audio).unwrap();
    let top = parse_boxes(&muxed).unwrap();

    let types: Vec<&[u8; 4]> = top.iter().map(|b| &b.box_type).collect();
    assert_eq!(
        types,
        vec![b"ftyp", b"moov", b"moof", b"mdat", b"moof", b"mdat"]
    );

    let moov_children = parse_boxes(&top[1].payload).unwrap();
    let traks: Vec<&Mp4Box> = moov_children
        .iter()
        .filter(|b| &b.box_type == b"trak")
        .collect();
    assert_eq!(traks.len(), 2);

    let tkhd1 = parse_boxes(&traks[0].payload).unwrap();
    let tkhd2 = parse_boxes(&traks[1].payload).unwrap();
    assert_eq!(
        u32::from_be_bytes(tkhd1[0].payload[12..16].try_into().unwrap()),
        1
    );
    assert_eq!(
        u32::from_be_bytes(tkhd2[0].payload[12..16].try_into().unwrap()),
        2
    );

    let moof1 = parse_boxes(&top[2].payload).unwrap();
    let moof2 = parse_boxes(&top[4].payload).unwrap();
    assert_eq!(
        u32::from_be_bytes(moof1[0].payload[4..8].try_into().unwrap()),
        1
    );
    assert_eq!(
        u32::from_be_bytes(moof2[0].payload[4..8].try_into().unwrap()),
        2
    );
    let tfhd2 = parse_boxes(&moof2[1].payload).unwrap();
    assert_eq!(
        u32::from_be_bytes(tfhd2[0].payload[4..8].try_into().unwrap()),
        2
    );

    assert_eq!(top[3].payload, vec![0xAA; 64]);
    assert_eq!(top[5].payload, vec![0xBB; 64]);
}

#[test]
fn streaming_mux_fmp4_files_matches_in_memory_and_handles_large_mdat() {
    let tmp = std::env::temp_dir().join(format!("adm_fmp4_stream_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // Build video & audio streams with payloads spanning multiple 64 KiB stream-copy chunks.
    let mut video = make_synthetic_fmp4(1, &[0x11, 0x22]);
    let big_moof_v = {
        let mut mfhd_p = vec![0u8; 8];
        mfhd_p[4..8].copy_from_slice(&3u32.to_be_bytes());
        let mut tfhd_p = vec![0u8; 8];
        tfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        let traf = Mp4Box::new(*b"traf", Mp4Box::new(*b"tfhd", tfhd_p).serialize());
        Mp4Box::new(
            *b"moof",
            serialize_children(&[Mp4Box::new(*b"mfhd", mfhd_p), traf]),
        )
    };
    let big_payload_v: Vec<u8> = (0..(150 * 1024)).map(|i| (i % 251) as u8).collect();
    video.extend_from_slice(&big_moof_v.serialize());
    // Encode the trailing video mdat with size32 == 0 (extends to EOF) to verify explicit header rewrite.
    video.extend_from_slice(&0u32.to_be_bytes());
    video.extend_from_slice(b"mdat");
    video.extend_from_slice(&big_payload_v);

    let audio = make_synthetic_fmp4(1, &[0xA1, 0xA2, 0xA3]);

    let v_path = tmp.join("video.fmp4");
    let a_path = tmp.join("audio.fmp4");
    let out_path = tmp.join("muxed.mp4");
    std::fs::write(&v_path, &video).unwrap();
    std::fs::write(&a_path, &audio).unwrap();

    let written = mux_fmp4_files(&v_path, &a_path, &out_path).unwrap();
    let disk_bytes = std::fs::read(&out_path).unwrap();
    assert_eq!(written, disk_bytes.len() as u64);

    let mem_bytes = mux_fmp4_tracks(&video, &audio).unwrap();
    assert_eq!(disk_bytes, mem_bytes);

    let boxes = parse_boxes(&disk_bytes).unwrap();
    assert_eq!(boxes.len(), 2 + 6 * 2); // ftyp + moov + 3 video + 3 audio (moof, mdat)
    assert_eq!(boxes[11].payload, big_payload_v);
    assert_eq!(boxes[13].payload, vec![0xA3; 64]);

    let _ = std::fs::remove_dir_all(&tmp);
}
