use super::*;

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

fn make_synthetic_fmp4(track_id: u32, payload_bytes: &[u8]) -> Vec<u8> {
    make_synthetic_fmp4_with_opts(track_id, b"vide", 1000, None, None, false, payload_bytes)
}

fn make_synthetic_fmp4_with_opts(
    track_id: u32,
    handler: &[u8; 4],
    timescale: u32,
    mehd_dur: Option<u32>,
    tfdt_times: Option<&[u64]>,
    use_base_data_offset: bool,
    payload_bytes: &[u8],
) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5mp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd_p[16..20].copy_from_slice(&mehd_dur.unwrap_or(5000).to_be_bytes());
    mvhd_p[96..100].copy_from_slice(&(track_id + 1).to_be_bytes());
    let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&track_id.to_be_bytes());
    let tkhd = Mp4Box::new(*b"tkhd", tkhd_p);
    let mdia = Mp4Box::new(
        *b"mdia",
        serialize_children(&[make_mdhd(timescale, 5000), make_hdlr(handler)]),
    );
    let trak = Mp4Box::new(*b"trak", serialize_children(&[tkhd, mdia]));

    let mut mvex_kids = Vec::new();
    if let Some(dur) = mehd_dur {
        let mut mehd_p = vec![0u8; 8];
        mehd_p[4..8].copy_from_slice(&dur.to_be_bytes());
        mvex_kids.push(Mp4Box::new(*b"mehd", mehd_p));
    }
    let mut trex_p = vec![0u8; 24];
    trex_p[4..8].copy_from_slice(&track_id.to_be_bytes());
    trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
    mvex_kids.push(Mp4Box::new(*b"trex", trex_p));
    let mvex = Mp4Box::new(*b"mvex", serialize_children(&mvex_kids));

    let moov = Mp4Box::new(*b"moov", serialize_children(&[mvhd, trak, mvex]));

    let mut out = serialize_children(&[ftyp, moov]);
    for (idx, &fill) in payload_bytes.iter().enumerate() {
        let moof_offset = out.len() as u64;
        let seq = (idx + 1) as u32;
        let mut mfhd_p = vec![0u8; 8];
        mfhd_p[4..8].copy_from_slice(&seq.to_be_bytes());
        let mut traf_kids = Vec::new();
        if use_base_data_offset {
            let mut tfhd_p = vec![0u8; 16];
            tfhd_p[3] = 0x01; // base-data-offset-present
            tfhd_p[4..8].copy_from_slice(&track_id.to_be_bytes());
            tfhd_p[8..16].copy_from_slice(&moof_offset.to_be_bytes());
            traf_kids.push(Mp4Box::new(*b"tfhd", tfhd_p));
        } else {
            let mut tfhd_p = vec![0u8; 8];
            tfhd_p[1] = 0x02; // default-base-is-moof
            tfhd_p[4..8].copy_from_slice(&track_id.to_be_bytes());
            traf_kids.push(Mp4Box::new(*b"tfhd", tfhd_p));
        }
        if let Some(times) = tfdt_times {
            let mut tfdt_p = vec![0u8; 12];
            tfdt_p[0] = 1;
            tfdt_p[4..12].copy_from_slice(&times[idx].to_be_bytes());
            traf_kids.push(Mp4Box::new(*b"tfdt", tfdt_p));
        }
        let traf = Mp4Box::new(*b"traf", serialize_children(&traf_kids));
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

fn make_synthetic_regular_mp4(
    track_id: u32,
    handler: &[u8; 4],
    movie_ts: u32,
    movie_dur: u32,
    payload: &[u8],
) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"isom\x00\x00\x02\x00isommp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[12..16].copy_from_slice(&movie_ts.to_be_bytes());
    mvhd_p[16..20].copy_from_slice(&movie_dur.to_be_bytes());
    mvhd_p[96..100].copy_from_slice(&(track_id + 1).to_be_bytes());
    let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&track_id.to_be_bytes());
    tkhd_p[20..24].copy_from_slice(&movie_dur.to_be_bytes());
    let tkhd = Mp4Box::new(*b"tkhd", tkhd_p);

    let build_moov = |chunk_off: u32| {
        let mut stco_p = vec![0u8; 12];
        stco_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        stco_p[8..12].copy_from_slice(&chunk_off.to_be_bytes());
        let stbl = Mp4Box::new(*b"stbl", Mp4Box::new(*b"stco", stco_p).serialize());
        let minf = Mp4Box::new(*b"minf", stbl.serialize());
        let mdia = Mp4Box::new(
            *b"mdia",
            serialize_children(&[make_mdhd(movie_ts, movie_dur), make_hdlr(handler), minf]),
        );
        let trak = Mp4Box::new(*b"trak", serialize_children(&[tkhd.clone(), mdia]));
        Mp4Box::new(*b"moov", serialize_children(&[mvhd.clone(), trak]))
    };

    let ftyp_bytes = ftyp.serialize();
    let placeholder_moov = build_moov(0).serialize();
    let mdat_payload_off = (ftyp_bytes.len() + placeholder_moov.len() + 8) as u32;
    let real_moov = build_moov(mdat_payload_off).serialize();
    let mdat = Mp4Box::new(*b"mdat", payload.to_vec()).serialize();
    [ftyp_bytes, real_moov, mdat].concat()
}

#[test]
fn lossless_fmp4_mux_merges_tracks_and_rewrites_track_ids() {
    let video = make_synthetic_fmp4_with_opts(1, b"vide", 1000, Some(1543000), None, false, &[0xAA]);
    let audio = make_synthetic_fmp4_with_opts(1, b"soun", 48000, Some(1543000), None, false, &[0xBB]);

    let muxed = mux_fmp4_tracks(&video, &audio).unwrap();
    let summary = inspect_mp4_tracks_reader(&mut Cursor::new(&muxed)).unwrap();
    assert!(summary.has_video && summary.has_audio && summary.is_fragmented);
    assert_eq!(summary.track_count, 2);

    let top = parse_boxes(&muxed).unwrap();
    let types: Vec<&[u8; 4]> = top.iter().map(|b| &b.box_type).collect();
    assert_eq!(
        types,
        vec![b"ftyp", b"moov", b"moof", b"mdat", b"moof", b"mdat"]
    );

    // Verify `mvex` preserves `mehd` alongside rewritten `trex` boxes.
    let moov_children = parse_boxes(&top[1].payload).unwrap();
    let mvex = moov_children.iter().find(|b| &b.box_type == b"mvex").unwrap();
    let mvex_kids = parse_boxes(&mvex.payload).unwrap();
    assert_eq!(&mvex_kids[0].box_type, b"mehd");
    assert_eq!(
        u32::from_be_bytes(mvex_kids[0].payload[4..8].try_into().unwrap()),
        1543000
    );

    assert_eq!(top[3].payload, vec![0xAA; 64]);
    assert_eq!(top[5].payload, vec![0xBB; 64]);
}

#[test]
fn fmp4_mux_interleaves_by_tfdt_and_relocates_base_data_offset() {
    // Video has 2 fragments at t=0s and t=10s (timescale 1000).
    // Audio has 3 fragments at t=0s, t=5s, t=12s (timescale 48000).
    let video = make_synthetic_fmp4_with_opts(
        1,
        b"vide",
        1000,
        Some(15000),
        Some(&[0, 10_000]),
        true,
        &[0x11, 0x22],
    );
    let audio = make_synthetic_fmp4_with_opts(
        1,
        b"soun",
        48_000,
        Some(15000),
        Some(&[0, 240_000, 576_000]),
        true,
        &[0xA1, 0xA2, 0xA3],
    );

    let muxed = mux_fmp4_tracks(&video, &audio).unwrap();
    let top = parse_boxes(&muxed).unwrap();
    let mdat_first_bytes: Vec<u8> = top
        .iter()
        .filter(|b| &b.box_type == b"mdat")
        .map(|b| b.payload[0])
        .collect();
    // Expected order: v@0s (0x11), a@0s (0xA1), a@5s (0xA2), v@10s (0x22), a@12s (0xA3).
    assert_eq!(mdat_first_bytes, vec![0x11, 0xA1, 0xA2, 0x22, 0xA3]);

    // Verify relocated `tfhd.base_data_offset` equals each moof's exact byte offset in output.
    let mut cur = Cursor::new(&muxed);
    let spans = scan_top_level_boxes(&mut cur).unwrap();
    for sp in spans.iter().filter(|s| &s.box_type == b"moof") {
        let moof = read_box_from_span(&mut cur, *sp).unwrap();
        let traf = parse_boxes(&moof.payload)
            .unwrap()
            .into_iter()
            .find(|b| &b.box_type == b"traf")
            .unwrap();
        let tfhd = parse_boxes(&traf.payload)
            .unwrap()
            .into_iter()
            .find(|b| &b.box_type == b"tfhd")
            .unwrap();
        let bdo = u64::from_be_bytes(tfhd.payload[8..16].try_into().unwrap());
        assert_eq!(bdo, sp.box_offset);
    }
}

#[test]
fn regular_non_fragmented_mp4_mux_merges_tracks_and_shifts_stco_offsets() {
    let v_payload = vec![0x55; 128];
    let a_payload = vec![0x77; 96];
    let video = make_synthetic_regular_mp4(1, b"vide", 1000, 12_000, &v_payload);
    let audio = make_synthetic_regular_mp4(1, b"soun", 48_000, 48_000 * 14, &a_payload);

    let v_only = inspect_mp4_tracks_reader(&mut Cursor::new(&video)).unwrap();
    assert!(v_only.has_video && !v_only.has_audio && !v_only.is_fragmented);

    let muxed = mux_fmp4_tracks(&video, &audio).unwrap();
    let summary = inspect_mp4_tracks_reader(&mut Cursor::new(&muxed)).unwrap();
    assert!(summary.has_video && summary.has_audio && !summary.is_fragmented);

    let mut cur = Cursor::new(&muxed);
    let spans = scan_top_level_boxes(&mut cur).unwrap();
    let mdats: Vec<BoxSpan> = spans
        .iter()
        .copied()
        .filter(|s| &s.box_type == b"mdat")
        .collect();
    assert_eq!(mdats.len(), 2);

    let moov = read_box_from_span(&mut cur, spans[1]).unwrap();
    let moov_kids = parse_boxes(&moov.payload).unwrap();
    // Movie duration should take max(12s, 14s) = 14000 in video's timescale=1000.
    let mvhd = moov_kids.iter().find(|b| &b.box_type == b"mvhd").unwrap();
    assert_eq!(read_mvhd_timescale_duration(mvhd), Some((1000, 14_000)));

    let extract_stco = |trak: &Mp4Box| -> u32 {
        let mdia = parse_boxes(&trak.payload)
            .unwrap()
            .into_iter()
            .find(|b| &b.box_type == b"mdia")
            .unwrap();
        let minf = parse_boxes(&mdia.payload)
            .unwrap()
            .into_iter()
            .find(|b| &b.box_type == b"minf")
            .unwrap();
        let stbl = parse_boxes(&minf.payload)
            .unwrap()
            .into_iter()
            .find(|b| &b.box_type == b"stbl")
            .unwrap();
        let stco = parse_boxes(&stbl.payload)
            .unwrap()
            .into_iter()
            .find(|b| &b.box_type == b"stco")
            .unwrap();
        u32::from_be_bytes(stco.payload[8..12].try_into().unwrap())
    };
    let traks: Vec<&Mp4Box> = moov_kids.iter().filter(|b| &b.box_type == b"trak").collect();
    assert_eq!(
        extract_stco(traks[0]) as u64,
        mdats[0].box_offset + mdats[0].header_len
    );
    assert_eq!(
        extract_stco(traks[1]) as u64,
        mdats[1].box_offset + mdats[1].header_len
    );
    assert_eq!(read_box_from_span(&mut cur, mdats[0]).unwrap().payload, v_payload);
    assert_eq!(read_box_from_span(&mut cur, mdats[1]).unwrap().payload, a_payload);
}

#[test]
fn mixed_fragmented_and_regular_mp4_returns_error_for_ffmpeg_fallback() {
    let fmp4 = make_synthetic_fmp4(1, &[0x11]);
    let regular = make_synthetic_regular_mp4(1, b"soun", 48_000, 48_000, &[0x22; 32]);
    assert!(mux_fmp4_tracks(&fmp4, &regular).is_err());
}

#[test]
fn streaming_mux_fmp4_files_matches_in_memory_and_handles_large_mdat() {
    let tmp = std::env::temp_dir().join(format!("adm_fmp4_stream_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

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
    video.extend_from_slice(&0u32.to_be_bytes());
    video.extend_from_slice(b"mdat");
    video.extend_from_slice(&big_payload_v);

    let audio = make_synthetic_fmp4_with_opts(1, b"soun", 48000, None, None, false, &[0xA1, 0xA2, 0xA3]);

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
    assert_eq!(boxes.len(), 2 + 6 * 2);
    assert_eq!(boxes[11].payload, big_payload_v);
    assert_eq!(boxes[13].payload, vec![0xA3; 64]);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn parse_boxes_rejects_64bit_size_addition_overflow() {
    let mut data = Vec::with_capacity(32);
    data.extend_from_slice(&8u32.to_be_bytes());
    data.extend_from_slice(b"free");
    data.extend_from_slice(&1u32.to_be_bytes());
    data.extend_from_slice(b"free");
    data.extend_from_slice(&(u64::MAX - 7).to_be_bytes());
    data.extend_from_slice(&[0u8; 8]);
    assert_eq!(data.len(), 32);

    assert!(matches!(parse_boxes(&data), Err(Mp4MuxError::Malformed(_))));
}

#[test]
fn fmp4_mux_relocates_bdo_and_trun_offset_when_64bit_headers_shrink() {
    fn make_64bit_header_box(box_type: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let total64 = 16u64 + payload.len() as u64;
        let mut out = Vec::with_capacity(total64 as usize);
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(box_type);
        out.extend_from_slice(&total64.to_be_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn build_fmp4_with_64bit_frag(handler: &[u8; 4], use_bdo: bool, fill: u8) -> Vec<u8> {
        let base = make_synthetic_fmp4_with_opts(1, handler, 1000, None, None, use_bdo, &[]);
        let moof_offset = base.len() as u64;
        let mut mfhd_p = vec![0u8; 8];
        mfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());

        let tfhd = if use_bdo {
            let mut p = vec![0u8; 16];
            p[3] = 0x01; // base-data-offset-present
            p[4..8].copy_from_slice(&1u32.to_be_bytes());
            p[8..16].copy_from_slice(&moof_offset.to_be_bytes());
            Mp4Box::new(*b"tfhd", p)
        } else {
            let mut p = vec![0u8; 8];
            p[1] = 0x02; // default-base-is-moof
            p[4..8].copy_from_slice(&1u32.to_be_bytes());
            Mp4Box::new(*b"tfhd", p)
        };

        let make_trun = |data_off: i32| {
            let mut p = Vec::new();
            p.extend_from_slice(&[0, 0, 0x02, 0x01]); // data_offset(0x1) | sample_size(0x200)
            p.extend_from_slice(&1u32.to_be_bytes());
            p.extend_from_slice(&data_off.to_be_bytes());
            p.extend_from_slice(&64u32.to_be_bytes());
            Mp4Box::new(*b"trun", p)
        };

        let est_payload = serialize_children(&[
            Mp4Box::new(*b"mfhd", mfhd_p.clone()),
            Mp4Box::new(*b"traf", serialize_children(&[tfhd.clone(), make_trun(0)])),
        ]);
        // Both moof and mdat use 16-byte 64-bit headers in input.
        let moof_len64 = 16 + est_payload.len();
        let data_off = (moof_len64 + 16) as i32;
        let real_payload = serialize_children(&[
            Mp4Box::new(*b"mfhd", mfhd_p),
            Mp4Box::new(*b"traf", serialize_children(&[tfhd, make_trun(data_off)])),
        ]);
        let mut out = base;
        out.extend_from_slice(&make_64bit_header_box(b"moof", &real_payload));
        out.extend_from_slice(&make_64bit_header_box(b"mdat", &vec![fill; 64]));
        out
    }

    // Video uses explicit base_data_offset; audio uses default-base-is-moof + trun.data_offset.
    // Neither has stsd, so mux_fmp4_tracks routes through fmp4::mux_fragmented_readers.
    let video = build_fmp4_with_64bit_frag(b"vide", true, 0xAA);
    let audio = build_fmp4_with_64bit_frag(b"soun", false, 0xBB);
    let muxed = mux_fmp4_tracks(&video, &audio).unwrap();

    let mut cur = Cursor::new(&muxed);
    let spans = scan_top_level_boxes(&mut cur).unwrap();
    let pairs: Vec<(BoxSpan, BoxSpan)> = spans
        .windows(2)
        .filter(|w| &w[0].box_type == b"moof" && &w[1].box_type == b"mdat")
        .map(|w| (w[0], w[1]))
        .collect();
    assert_eq!(pairs.len(), 2);

    for (idx, (moof_sp, mdat_sp)) in pairs.into_iter().enumerate() {
        let moof = read_box_from_span(&mut cur, moof_sp).unwrap();
        let traf = parse_boxes(&moof.payload)
            .unwrap()
            .into_iter()
            .find(|b| &b.box_type == b"traf")
            .unwrap();
        let traf_kids = parse_boxes(&traf.payload).unwrap();
        let tfhd = traf_kids.iter().find(|b| &b.box_type == b"tfhd").unwrap();
        let trun = traf_kids.iter().find(|b| &b.box_type == b"trun").unwrap();
        let trun_off = i32::from_be_bytes(trun.payload[8..12].try_into().unwrap()) as i128;
        let expected_mdat_payload = (mdat_sp.box_offset + mdat_sp.header_len) as i128;
        if idx == 0 {
            let bdo = u64::from_be_bytes(tfhd.payload[8..16].try_into().unwrap()) as i128;
            assert_eq!(bdo + trun_off, expected_mdat_payload);
        } else {
            assert_eq!(moof_sp.box_offset as i128 + trun_off, expected_mdat_payload);
        }
    }
}
