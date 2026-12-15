use std::io::Cursor;

use crate::mp4_mux::{
    Mp4Box, inspect_mp4_tracks_reader, mux_fmp4_tracks, parse_boxes, serialize_children,
};

struct FragSpec<'a> {
    tfdt: u64,
    samples: &'a [(u32, i32, bool, Vec<u8>)], // (duration, cto, is_sync, bytes)
}

fn make_realistic_fmp4(
    handler: &[u8; 4],
    codec_fourcc: &[u8; 4],
    movie_ts: u32,
    media_ts: u32,
    trun_v1: bool,
    elst_entry: Option<(u32, i32)>,
    frags: &[FragSpec<'_>],
) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5dashmp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[12..16].copy_from_slice(&movie_ts.to_be_bytes());
    mvhd_p[96..100].copy_from_slice(&2u32.to_be_bytes());
    let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&1u32.to_be_bytes());
    let tkhd = Mp4Box::new(*b"tkhd", tkhd_p);

    let mut mdhd_p = vec![0u8; 24];
    mdhd_p[12..16].copy_from_slice(&media_ts.to_be_bytes());
    let mdhd = Mp4Box::new(*b"mdhd", mdhd_p);

    let mut hdlr_p = vec![0u8; 25];
    hdlr_p[8..12].copy_from_slice(handler);
    let hdlr = Mp4Box::new(*b"hdlr", hdlr_p);

    // Minimal valid single-entry stsd carrying codec fourcc
    let entry_box = Mp4Box::new(*codec_fourcc, vec![0u8; 24]);
    let mut stsd_p = vec![0u8; 8];
    stsd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    stsd_p.extend_from_slice(&entry_box.serialize());
    let stbl = Mp4Box::new(*b"stbl", Mp4Box::new(*b"stsd", stsd_p).serialize());
    let minf = Mp4Box::new(*b"minf", stbl.serialize());
    let mdia = Mp4Box::new(*b"mdia", serialize_children(&[mdhd, hdlr, minf]));

    let mut trak_kids = vec![tkhd];
    if let Some((seg_dur, media_time)) = elst_entry {
        let mut elst_p = Vec::with_capacity(20);
        elst_p.extend_from_slice(&[0, 0, 0, 0]);
        elst_p.extend_from_slice(&1u32.to_be_bytes());
        elst_p.extend_from_slice(&seg_dur.to_be_bytes());
        elst_p.extend_from_slice(&media_time.to_be_bytes());
        elst_p.extend_from_slice(&1i16.to_be_bytes());
        elst_p.extend_from_slice(&0i16.to_be_bytes());
        trak_kids.push(Mp4Box::new(
            *b"edts",
            Mp4Box::new(*b"elst", elst_p).serialize(),
        ));
    }
    trak_kids.push(mdia);
    let trak = Mp4Box::new(*b"trak", serialize_children(&trak_kids));

    let mut trex_p = vec![0u8; 24];
    trex_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
    let mvex = Mp4Box::new(*b"mvex", Mp4Box::new(*b"trex", trex_p).serialize());
    let moov = Mp4Box::new(*b"moov", serialize_children(&[mvhd, trak, mvex]));

    let mut out = serialize_children(&[ftyp, moov]);
    for (idx, frag) in frags.iter().enumerate() {
        let mut mfhd_p = vec![0u8; 8];
        mfhd_p[4..8].copy_from_slice(&((idx + 1) as u32).to_be_bytes());

        let mut tfhd_p = vec![0u8; 8];
        tfhd_p[1] = 0x02; // default-base-is-moof
        tfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());

        let mut tfdt_p = vec![0u8; 12];
        tfdt_p[0] = 1;
        tfdt_p[4..12].copy_from_slice(&frag.tfdt.to_be_bytes());

        let has_cto = frag.samples.iter().any(|s| s.1 != 0);
        // flags: data_offset(0x1) | duration(0x100) | size(0x200) | flags(0x400) | optional cto(0x800)
        let trun_flags: u32 = 0x000701 | if has_cto { 0x000800 } else { 0 };
        let build_trun = |data_off: i32| -> Mp4Box {
            let mut p = Vec::new();
            p.push(if trun_v1 { 1 } else { 0 });
            p.push(((trun_flags >> 16) & 0xff) as u8);
            p.push(((trun_flags >> 8) & 0xff) as u8);
            p.push((trun_flags & 0xff) as u8);
            p.extend_from_slice(&(frag.samples.len() as u32).to_be_bytes());
            p.extend_from_slice(&data_off.to_be_bytes());
            for (dur, cto, is_sync, bytes) in frag.samples {
                p.extend_from_slice(&dur.to_be_bytes());
                p.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
                let sf: u32 = if *is_sync { 0x0200_0000 } else { 0x0101_0000 };
                p.extend_from_slice(&sf.to_be_bytes());
                if has_cto {
                    p.extend_from_slice(&cto.to_be_bytes());
                }
            }
            Mp4Box::new(*b"trun", p)
        };

        let est_moof = Mp4Box::new(
            *b"moof",
            serialize_children(&[
                Mp4Box::new(*b"mfhd", mfhd_p.clone()),
                Mp4Box::new(
                    *b"traf",
                    serialize_children(&[
                        Mp4Box::new(*b"tfhd", tfhd_p.clone()),
                        Mp4Box::new(*b"tfdt", tfdt_p.clone()),
                        build_trun(0),
                    ]),
                ),
            ]),
        )
        .serialize();
        let data_off = (est_moof.len() + 8) as i32;
        let real_moof = Mp4Box::new(
            *b"moof",
            serialize_children(&[
                Mp4Box::new(*b"mfhd", mfhd_p),
                Mp4Box::new(
                    *b"traf",
                    serialize_children(&[
                        Mp4Box::new(*b"tfhd", tfhd_p),
                        Mp4Box::new(*b"tfdt", tfdt_p),
                        build_trun(data_off),
                    ]),
                ),
            ]),
        );

        let mut mdat_payload = Vec::new();
        for s in frag.samples {
            mdat_payload.extend_from_slice(&s.3);
        }
        out.extend_from_slice(&real_moof.serialize());
        out.extend_from_slice(&Mp4Box::new(*b"mdat", mdat_payload).serialize());
    }
    out
}

fn find_child<'a>(boxes: &'a [Mp4Box], fourcc: &[u8; 4]) -> Option<&'a Mp4Box> {
    boxes.iter().find(|b| &b.box_type == fourcc)
}

fn read_trak_stbl(trak: &Mp4Box) -> Vec<Mp4Box> {
    let tk = parse_boxes(&trak.payload).unwrap();
    let mdia = find_child(&tk, b"mdia").unwrap();
    let mk = parse_boxes(&mdia.payload).unwrap();
    let minf = find_child(&mk, b"minf").unwrap();
    let mfk = parse_boxes(&minf.payload).unwrap();
    let stbl = find_child(&mfk, b"stbl").unwrap();
    parse_boxes(&stbl.payload).unwrap()
}

fn extract_samples_from_standard_mp4(mp4: &[u8], trak: &Mp4Box) -> Vec<Vec<u8>> {
    let stbl = read_trak_stbl(trak);
    let stsc = find_child(&stbl, b"stsc").unwrap();
    let stsz = find_child(&stbl, b"stsz").unwrap();
    let stco = find_child(&stbl, b"stco").unwrap();

    let n_samples = u32::from_be_bytes(stsz.payload[8..12].try_into().unwrap()) as usize;
    let sizes: Vec<usize> = (0..n_samples)
        .map(|i| {
            let off = 12 + i * 4;
            u32::from_be_bytes(stsz.payload[off..off + 4].try_into().unwrap()) as usize
        })
        .collect();

    let n_chunks = u32::from_be_bytes(stco.payload[4..8].try_into().unwrap()) as usize;
    let offsets: Vec<usize> = (0..n_chunks)
        .map(|i| {
            let off = 8 + i * 4;
            u32::from_be_bytes(stco.payload[off..off + 4].try_into().unwrap()) as usize
        })
        .collect();

    let n_stsc = u32::from_be_bytes(stsc.payload[4..8].try_into().unwrap()) as usize;
    let stsc_entries: Vec<(usize, usize)> = (0..n_stsc)
        .map(|i| {
            let off = 8 + i * 12;
            (
                u32::from_be_bytes(stsc.payload[off..off + 4].try_into().unwrap()) as usize,
                u32::from_be_bytes(stsc.payload[off + 4..off + 8].try_into().unwrap()) as usize,
            )
        })
        .collect();

    let mut out = Vec::with_capacity(n_samples);
    let mut s_idx = 0usize;
    for chunk_1 in 1..=n_chunks {
        let spc = stsc_entries
            .iter()
            .rev()
            .find(|&&(first, _)| first <= chunk_1)
            .unwrap()
            .1;
        let mut cursor = offsets[chunk_1 - 1];
        for _ in 0..spc {
            let sz = sizes[s_idx];
            out.push(mp4[cursor..cursor + sz].to_vec());
            cursor += sz;
            s_idx += 1;
        }
    }
    assert_eq!(s_idx, n_samples);
    out
}

#[test]
fn defrags_douyin_style_fmp4_fixes_tfdt_origin_gap_ctts_elst_and_interleaves_losslessly() {
    // Video: timescale 15360 (~30fps = 512 ticks/frame), B-frame CTO (+1024, 0, -512),
    // sentinel elst seg_dur=0, and a 128-tick inter-fragment tfdt gap before fragment 2.
    let v_f1 = vec![
        (512, 1024, true, vec![0x11; 120]),
        (512, 0, false, vec![0x12; 80]),
        (512, -512, false, vec![0x13; 70]),
    ];
    let v_f2 = vec![
        (512, 512, true, vec![0x14; 140]),
        (512, 0, false, vec![0x15; 90]),
    ];
    let video = make_realistic_fmp4(
        b"vide",
        b"avc1",
        1000,
        15360,
        true,
        Some((0, 1024)),
        &[
            FragSpec {
                tfdt: 0,
                samples: &v_f1,
            },
            FragSpec {
                tfdt: 512 * 3 + 128, // +128 tick VFR gap across fragment boundary
                samples: &v_f2,
            },
        ],
    );

    // Audio: timescale 44100, AAC priming elst (seg_dur=0, media_time=1024),
    // and mismatched initial tfdt = 88200 (2.0s ahead of video origin!).
    let a_f1 = vec![
        (1024, 0, true, vec![0xA1; 40]),
        (1024, 0, true, vec![0xA2; 42]),
    ];
    let a_f2 = vec![
        (1024, 0, true, vec![0xA3; 44]),
        (1024, 0, true, vec![0xA4; 46]),
    ];
    let audio = make_realistic_fmp4(
        b"soun",
        b"mp4a",
        44100,
        44100,
        false,
        Some((0, 88200 + 1024)),
        &[
            FragSpec {
                tfdt: 88200,
                samples: &a_f1,
            },
            FragSpec {
                tfdt: 88200 + 2048,
                samples: &a_f2,
            },
        ],
    );

    let muxed = mux_fmp4_tracks(&video, &audio).unwrap();
    let summary = inspect_mp4_tracks_reader(&mut Cursor::new(&muxed)).unwrap();
    assert!(summary.has_video && summary.has_audio);
    assert!(
        !summary.is_fragmented,
        "realistic fMP4 must de-fragment to standard MP4"
    );

    let top = parse_boxes(&muxed).unwrap();
    let types: Vec<&[u8; 4]> = top.iter().map(|b| &b.box_type).collect();
    assert_eq!(types, vec![b"ftyp", b"moov", b"mdat"]);

    let moov_kids = parse_boxes(&top[1].payload).unwrap();
    let traks: Vec<&Mp4Box> = moov_kids
        .iter()
        .filter(|b| &b.box_type == b"trak")
        .collect();
    assert_eq!(traks.len(), 2);

    // 1. Verify video stts compensated the +128 tick inter-fragment gap (total = 512*5 + 128 = 2688)
    let v_stbl = read_trak_stbl(traks[0]);
    let v_stts = find_child(&v_stbl, b"stts").unwrap();
    let run_count = u32::from_be_bytes(v_stts.payload[4..8].try_into().unwrap()) as usize;
    let mut total_v_dur = 0u64;
    for i in 0..run_count {
        let off = 8 + i * 8;
        let cnt = u32::from_be_bytes(v_stts.payload[off..off + 4].try_into().unwrap()) as u64;
        let dur = u32::from_be_bytes(v_stts.payload[off + 4..off + 8].try_into().unwrap()) as u64;
        total_v_dur += cnt * dur;
    }
    assert_eq!(total_v_dur, 512 * 5 + 128);

    // 2. Verify video ctts (v1 signed preserved) and stss (sync samples #1 and #4)
    let v_ctts = find_child(&v_stbl, b"ctts").unwrap();
    assert_eq!(
        v_ctts.payload[0], 1,
        "negative B-frame CTO must emit ctts version 1"
    );
    let v_stss = find_child(&v_stbl, b"stss").unwrap();
    assert_eq!(
        u32::from_be_bytes(v_stss.payload[4..8].try_into().unwrap()),
        2
    );
    assert_eq!(
        u32::from_be_bytes(v_stss.payload[8..12].try_into().unwrap()),
        1
    );
    assert_eq!(
        u32::from_be_bytes(v_stss.payload[12..16].try_into().unwrap()),
        4
    );

    // 3. Verify audio elst replaced sentinel seg_dur=0 with real duration and stripped the 2.0s tfdt offset
    let a_kids = parse_boxes(&traks[1].payload).unwrap();
    let a_edts = find_child(&a_kids, b"edts").unwrap();
    let a_edts_kids = parse_boxes(&a_edts.payload).unwrap();
    let a_elst = find_child(&a_edts_kids, b"elst").unwrap();
    let a_seg_dur = u32::from_be_bytes(a_elst.payload[8..12].try_into().unwrap());
    let a_media_time = i32::from_be_bytes(a_elst.payload[12..16].try_into().unwrap());
    assert!(
        a_seg_dur > 0,
        "sentinel seg_dur=0 must be replaced with real movie duration"
    );
    assert_eq!(
        a_media_time, 1024,
        "2.0s tfdt origin must be stripped while keeping 1024 priming"
    );

    // 4. Verify bit-exact lossless payload extraction for every video & audio sample
    let v_out = extract_samples_from_standard_mp4(&muxed, traks[0]);
    assert_eq!(
        v_out,
        vec![
            vec![0x11; 120],
            vec![0x12; 80],
            vec![0x13; 70],
            vec![0x14; 140],
            vec![0x15; 90]
        ]
    );
    let a_out = extract_samples_from_standard_mp4(&muxed, traks[1]);
    assert_eq!(
        a_out,
        vec![
            vec![0xA1; 40],
            vec![0xA2; 42],
            vec![0xA3; 44],
            vec![0xA4; 46]
        ]
    );
}

#[test]
fn preserves_subsecond_intentional_av_start_offset_via_elst_empty_edit() {
    let v_samples = vec![
        (1000, 0, true, vec![0x21; 64]),
        (1000, 0, false, vec![0x22; 64]),
    ];
    let a_samples = vec![
        (1024, 0, true, vec![0xB1; 32]),
        (1024, 0, true, vec![0xB2; 32]),
    ];
    let video = make_realistic_fmp4(
        b"vide",
        b"avc1",
        1000,
        30000,
        false,
        None,
        &[FragSpec {
            tfdt: 0,
            samples: &v_samples,
        }],
    );
    // Audio intentionally starts 50ms (2400 / 48000) after video
    let audio = make_realistic_fmp4(
        b"soun",
        b"mp4a",
        1000,
        48000,
        false,
        None,
        &[FragSpec {
            tfdt: 2400,
            samples: &a_samples,
        }],
    );

    let muxed = mux_fmp4_tracks(&video, &audio).unwrap();
    let top = parse_boxes(&muxed).unwrap();
    let moov_kids = parse_boxes(&top[1].payload).unwrap();
    let a_trak = moov_kids
        .iter()
        .filter(|b| &b.box_type == b"trak")
        .nth(1)
        .unwrap();
    let a_kids = parse_boxes(&a_trak.payload).unwrap();
    let a_edts = find_child(&a_kids, b"edts").unwrap();
    let a_edts_kids = parse_boxes(&a_edts.payload).unwrap();
    let a_elst = find_child(&a_edts_kids, b"elst").unwrap();
    assert_eq!(
        u32::from_be_bytes(a_elst.payload[4..8].try_into().unwrap()),
        2
    );
    // First edit: empty edit (media_time == -1) of 50ms in movie timescale 1000
    assert_eq!(
        u32::from_be_bytes(a_elst.payload[8..12].try_into().unwrap()),
        50
    );
    assert_eq!(
        i32::from_be_bytes(a_elst.payload[12..16].try_into().unwrap()),
        -1
    );
}
