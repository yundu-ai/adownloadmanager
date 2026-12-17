use std::io::Cursor;
use std::path::PathBuf;

use adm_media::dash::parse_iso8601_duration;
use adm_media::hls::{HlsPlaylist, parse_m3u8};
use adm_media::mp4_mux::{
    Mp4Box, inspect_mp4_tracks_reader, mux_fmp4_readers, parse_boxes, scale_duration,
};
use adm_media::pipeline::{ProgressTracker, detect_hls_drm_method};
use adm_media::remux::{infer_ffmpeg_container_format, is_mp4_compatible_output};
use adm_media::subtitles::{SubtitleCue, deduplicate_rolling_cues};
use proptest::prelude::*;

// P-18: parse_iso8601_duration
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p18_iso8601_full_and_partial_durations_match_formula(
        days in 0u32..500,
        hours in 0u32..100,
        mins in 0u32..120,
        secs_whole in 0u32..120,
        secs_millis in 0u32..1000,
    ) {
        let secs = secs_whole as f64 + (secs_millis as f64) / 1000.0;
        let full = parse_iso8601_duration(&format!("P{days}DT{hours}H{mins}M{secs:.3}S")).unwrap();
        let exp_full = 86_400.0 * days as f64 + 3_600.0 * hours as f64 + 60.0 * mins as f64 + secs;
        prop_assert!((full - exp_full).abs() <= 1e-6);

        let pt = parse_iso8601_duration(&format!("PT{hours}H{mins}M{secs:.3}S")).unwrap();
        let exp_pt = 3_600.0 * hours as f64 + 60.0 * mins as f64 + secs;
        prop_assert!((pt - exp_pt).abs() <= 1e-6);

        let pd = parse_iso8601_duration(&format!("P{days}D")).unwrap();
        prop_assert!((pd - 86_400.0 * days as f64).abs() <= 1e-6);
    }

    #[test]
    fn p18_iso8601_malformed_and_arbitrary_never_panic(
        malformed in prop_oneof![
            Just("".to_string()), Just("PT1e309S".to_string()), Just("PTinfS".to_string()),
            Just("PTNaNS".to_string()), Just("123S".to_string()), Just("P-1D".to_string()),
            Just("P1Y".to_string()), Just("PT-5S".to_string()), Just("PT1.2.3S".to_string()),
            "[A-OQ-Z0-9]{1,16}".prop_map(|s| s),
        ],
        arbitrary in ".*",
    ) {
        prop_assert_eq!(parse_iso8601_duration(&malformed), None);
        if let Some(v) = parse_iso8601_duration(&arbitrary) {
            prop_assert!(v.is_finite() && v >= 0.0);
        }
    }
}

// P-19: deduplicate_rolling_cues
fn rolling_cues_strategy() -> impl Strategy<Value = Vec<SubtitleCue>> {
    let vocab = prop_oneof![Just("hello"), Just("world"), Just("test"), Just("line"), Just("cap")];
    prop::collection::vec(
        (0u64..10_000, 100u64..2_000, prop::collection::vec(vocab, 0..=4), any::<bool>()),
        0..=20,
    )
    .prop_map(|items| {
        items
            .into_iter()
            .map(|(start, dur, words, multiline)| SubtitleCue {
                start_ms: start,
                end_ms: start + dur,
                text: words.join(if multiline { "\n" } else { " " }),
            })
            .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p19_deduplicate_rolling_cues_invariants_and_idempotence(cues in rolling_cues_strategy()) {
        let out = deduplicate_rolling_cues(cues);
        for cue in &out {
            prop_assert!(!cue.text.trim().is_empty(), "empty cue emitted");
        }
        for pair in out.windows(2) {
            let (prev, cur) = (&pair[0], &pair[1]);
            prop_assert!(prev.start_ms <= cur.start_ms);
            if prev.start_ms < cur.start_ms {
                prop_assert!(prev.end_ms <= cur.start_ms, "overlapping cues: {prev:?} vs {cur:?}");
            }
            if cur.start_ms <= prev.end_ms.saturating_add(250) {
                prop_assert_ne!(&prev.text, &cur.text, "adjacent duplicate cue");
                if prev.text.lines().count() == 1 && cur.text.lines().count() == 1 {
                    prop_assert!(!cur.text.starts_with(&prev.text), "doubled prefix: {prev:?} -> {cur:?}");
                }
            }
        }
        prop_assert_eq!(deduplicate_rolling_cues(out.clone()), out);
    }
}

// P-21: ProgressTracker stateful model property
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p21_progress_tracker_stateful_invariants(
        n in 1usize..=32,
        raw_ops in prop::collection::vec((0u8..4, 0usize..32, 0u64..1_000_000), 1..=80),
    ) {
        let tracker = ProgressTracker::new(n);
        let mut model_state = vec![0u8; n]; // 0=pending, 1=active, 2=done
        let mut model_done_bytes = 0u64;

        for (kind, raw_idx, bytes) in raw_ops {
            let idx = raw_idx % n;
            match kind {
                0 if model_state[idx] == 0 => {
                    tracker.mark_precompleted(idx, bytes);
                    model_state[idx] = 2;
                    model_done_bytes += bytes;
                }
                1 if model_state[idx] == 0 => {
                    tracker.mark_active(idx);
                    model_state[idx] = 1;
                }
                2 if model_state[idx] == 1 => {
                    tracker.mark_done(idx, bytes);
                    model_state[idx] = 2;
                    model_done_bytes += bytes;
                }
                3 if model_state[idx] == 1 => {
                    tracker.mark_failed(idx);
                    model_state[idx] = 0;
                }
                _ => continue,
            }
            let snap = tracker.snapshot(0, "test".into());
            let active = model_state.iter().filter(|&&s| s == 1).count();
            let done = model_state.iter().filter(|&&s| s == 2).count();
            prop_assert_eq!(snap.active_workers, active);
            prop_assert!(snap.active_workers <= n);
            prop_assert_eq!(snap.downloaded_segments, done);
            prop_assert!(snap.downloaded_segments <= n);
            prop_assert_eq!(snap.completed_segment_bytes, model_done_bytes);
            prop_assert_eq!(&snap.segment_states, &model_state);
        }
    }
}

// P-22: parse_m3u8 / detect_hls_drm_method
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p22_hls_drm_zero_false_negatives(
        drm_key in prop_oneof![
            Just(r#"METHOD=SAMPLE-AES,URI="https://drm.example/k""#),
            Just(r#"METHOD=SAMPLE-AES-CTR,URI="https://drm.example/k""#),
            Just(r#"METHOD=SAMPLE-AES-CENC,URI="https://drm.example/k""#),
            Just(r#"METHOD=AES-128,URI="skd://fp",KEYFORMAT="com.apple.streamingkeydelivery""#),
            Just(r#"METHOD=AES-128,URI="data:text/plain;base64,AA==",KEYFORMAT="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed""#),
            Just(r#"METHOD=AES-128,URI="https://pr.example/k",KEYFORMAT="urn:uuid:9a04f079-9840-4286-ab92-e65be0885f95""#),
        ],
        seg_count in 1usize..=5,
    ) {
        let mut media = format!("#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:{drm_key}\n");
        for i in 0..seg_count {
            media.push_str(&format!("#EXTINF:6.0,\nseg{i}.ts\n"));
        }
        media.push_str("#EXT-X-ENDLIST\n");
        let HlsPlaylist::Media(pl) = parse_m3u8(&media, "https://cdn.example/i.m3u8").unwrap() else {
            prop_assert!(false, "expected media playlist");
            unreachable!();
        };
        prop_assert!(detect_hls_drm_method(&pl).is_some());

        let master = format!(
            "#EXTM3U\n#EXT-X-SESSION-KEY:{drm_key}\n#EXT-X-STREAM-INF:BANDWIDTH=1000000\nv.m3u8\n"
        );
        let HlsPlaylist::Master(m) = parse_m3u8(&master, "https://cdn.example/m.m3u8").unwrap() else {
            prop_assert!(false, "expected master playlist");
            unreachable!();
        };
        prop_assert!(!m.session_drm_systems.is_empty());
    }

    #[test]
    fn p22_hls_plain_or_aes128_zero_false_positives(
        key_line in prop_oneof![
            Just(None),
            Just(Some(r#"METHOD=NONE"#)),
            Just(Some(r#"METHOD=AES-128,URI="https://cdn.example/key.bin""#)),
            Just(Some(r#"METHOD=AES-128,URI="k.bin",IV=0x00000000000000000000000000000001,KEYFORMAT="identity""#)),
        ],
        seg_count in 1usize..=5,
    ) {
        let mut media = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:6\n");
        if let Some(kl) = key_line {
            media.push_str(&format!("#EXT-X-KEY:{kl}\n"));
        }
        for i in 0..seg_count {
            media.push_str(&format!("#EXTINF:6.0,\nseg{i}.ts\n"));
        }
        media.push_str("#EXT-X-ENDLIST\n");
        let HlsPlaylist::Media(pl) = parse_m3u8(&media, "https://cdn.example/i.m3u8").unwrap() else {
            prop_assert!(false, "expected media playlist");
            unreachable!();
        };
        prop_assert_eq!(detect_hls_drm_method(&pl), None);

        let mut master = String::from("#EXTM3U\n");
        if let Some(kl) = key_line {
            master.push_str(&format!("#EXT-X-SESSION-KEY:{kl}\n"));
        }
        master.push_str("#EXT-X-STREAM-INF:BANDWIDTH=1000000\nv.m3u8\n");
        let HlsPlaylist::Master(m) = parse_m3u8(&master, "https://cdn.example/m.m3u8").unwrap() else {
            prop_assert!(false, "expected master playlist");
            unreachable!();
        };
        prop_assert!(m.session_drm_systems.is_empty());
    }
}

// P-23: infer_ffmpeg_container_format & is_mp4_compatible_output
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p23_container_format_and_mp4_compat_invariants(
        stem in "[a-zA-Z0-9_-]{1,16}",
        ext in prop_oneof![
            Just(""), Just("mp4"), Just("m4v"), Just("m4a"), Just("mkv"), Just("webm"),
            Just("flv"), Just("ts"), Just("m2ts"), Just("mp3"), Just("ogg"),
            Just("opus"), Just("aac"), Just("flac"), Just("xyz"),
        ],
        upper_mask in any::<u16>(),
    ) {
        let mixed_ext: String = ext.chars().enumerate().map(|(i, c)| {
            if ((upper_mask >> (i % 16)) & 1) == 1 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }
        }).collect();
        let lower = if ext.is_empty() { stem.clone() } else { format!("{stem}.{ext}") };
        let mixed = if ext.is_empty() { stem } else { format!("{stem}.{mixed_ext}") };

        let (p_lower, p_mixed, p_part) = (
            PathBuf::from(&lower),
            PathBuf::from(&mixed),
            PathBuf::from(format!("{mixed}.admpart")),
        );
        prop_assert_eq!(infer_ffmpeg_container_format(&p_lower), infer_ffmpeg_container_format(&p_mixed));
        prop_assert_eq!(is_mp4_compatible_output(&p_lower), is_mp4_compatible_output(&p_mixed));
        prop_assert_eq!(infer_ffmpeg_container_format(&p_part), infer_ffmpeg_container_format(&p_mixed));
        prop_assert_eq!(is_mp4_compatible_output(&p_part), is_mp4_compatible_output(&p_mixed));
        if is_mp4_compatible_output(&p_mixed) {
            prop_assert_eq!(infer_ffmpeg_container_format(&p_mixed), "mp4");
        }
    }
}

// P-25: scale_duration + randomized fMP4 defrag/muxing
fn ser_boxes(boxes: &[Mp4Box]) -> Vec<u8> {
    boxes.iter().flat_map(|b| b.serialize()).collect()
}

fn build_synthetic_fmp4(
    handler: &[u8; 4],
    codec: &[u8; 4],
    movie_ts: u32,
    media_ts: u32,
    base_tfdt: u64,
    frags: &[Vec<(u32, Vec<u8>)>],
) -> Vec<u8> {
    let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5dashmp41".to_vec());
    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[12..16].copy_from_slice(&movie_ts.to_be_bytes());
    mvhd_p[96..100].copy_from_slice(&2u32.to_be_bytes());
    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&1u32.to_be_bytes());
    let mut mdhd_p = vec![0u8; 24];
    mdhd_p[12..16].copy_from_slice(&media_ts.to_be_bytes());
    let mut hdlr_p = vec![0u8; 25];
    hdlr_p[8..12].copy_from_slice(handler);

    let mut stsd_p = vec![0u8; 8];
    stsd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    stsd_p.extend_from_slice(&Mp4Box::new(*codec, vec![0u8; 24]).serialize());
    let stbl = Mp4Box::new(*b"stbl", Mp4Box::new(*b"stsd", stsd_p).serialize());
    let mdia = Mp4Box::new(*b"mdia", ser_boxes(&[
        Mp4Box::new(*b"mdhd", mdhd_p),
        Mp4Box::new(*b"hdlr", hdlr_p),
        Mp4Box::new(*b"minf", stbl.serialize()),
    ]));
    let trak = Mp4Box::new(*b"trak", ser_boxes(&[Mp4Box::new(*b"tkhd", tkhd_p), mdia]));

    let mut trex_p = vec![0u8; 24];
    trex_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
    let moov = Mp4Box::new(*b"moov", ser_boxes(&[
        Mp4Box::new(*b"mvhd", mvhd_p),
        trak,
        Mp4Box::new(*b"mvex", Mp4Box::new(*b"trex", trex_p).serialize()),
    ]));

    let mut out = ser_boxes(&[ftyp, moov]);
    let mut cur_tfdt = base_tfdt;
    for (idx, samples) in frags.iter().enumerate() {
        let mut mfhd_p = vec![0u8; 8];
        mfhd_p[4..8].copy_from_slice(&((idx + 1) as u32).to_be_bytes());
        let mut tfhd_p = vec![0u8; 8];
        tfhd_p[1] = 0x02;
        tfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        let mut tfdt_p = vec![0u8; 12];
        tfdt_p[0] = 1;
        tfdt_p[4..12].copy_from_slice(&cur_tfdt.to_be_bytes());

        let make_moof = |data_off: i32| {
            let mut trun_p = vec![0, 0x00, 0x07, 0x01];
            trun_p.extend_from_slice(&(samples.len() as u32).to_be_bytes());
            trun_p.extend_from_slice(&data_off.to_be_bytes());
            for (i, (dur, bytes)) in samples.iter().enumerate() {
                trun_p.extend_from_slice(&dur.to_be_bytes());
                trun_p.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
                trun_p.extend_from_slice(&(if i == 0 { 0x0200_0000u32 } else { 0x0101_0000 }).to_be_bytes());
            }
            Mp4Box::new(*b"moof", ser_boxes(&[
                Mp4Box::new(*b"mfhd", mfhd_p.clone()),
                Mp4Box::new(*b"traf", ser_boxes(&[
                    Mp4Box::new(*b"tfhd", tfhd_p.clone()),
                    Mp4Box::new(*b"tfdt", tfdt_p.clone()),
                    Mp4Box::new(*b"trun", trun_p),
                ])),
            ]))
        };
        let est_len = make_moof(0).serialize().len();
        out.extend_from_slice(&make_moof((est_len + 8) as i32).serialize());
        let mut mdat_p = Vec::new();
        for (dur, bytes) in samples {
            cur_tfdt += *dur as u64;
            mdat_p.extend_from_slice(bytes);
        }
        out.extend_from_slice(&Mp4Box::new(*b"mdat", mdat_p).serialize());
    }
    out
}

fn read_standard_track_samples(mp4: &[u8], trak: &Mp4Box) -> Vec<Vec<u8>> {
    let find = |bs: &[Mp4Box], tag: &[u8; 4]| bs.iter().find(|b| &b.box_type == tag).unwrap().clone();
    let mdia = find(&parse_boxes(&trak.payload).unwrap(), b"mdia");
    let minf = find(&parse_boxes(&mdia.payload).unwrap(), b"minf");
    let stbl = parse_boxes(&find(&parse_boxes(&minf.payload).unwrap(), b"stbl").payload).unwrap();
    let (stsc, stsz) = (find(&stbl, b"stsc"), find(&stbl, b"stsz"));

    let n_samples = u32::from_be_bytes(stsz.payload[8..12].try_into().unwrap()) as usize;
    let sizes: Vec<usize> = (0..n_samples)
        .map(|i| u32::from_be_bytes(stsz.payload[12 + i * 4..16 + i * 4].try_into().unwrap()) as usize)
        .collect();
    let offsets: Vec<usize> = if let Some(stco) = stbl.iter().find(|b| &b.box_type == b"stco") {
        let n = u32::from_be_bytes(stco.payload[4..8].try_into().unwrap()) as usize;
        (0..n).map(|i| u32::from_be_bytes(stco.payload[8 + i * 4..12 + i * 4].try_into().unwrap()) as usize).collect()
    } else {
        let co64 = find(&stbl, b"co64");
        let n = u32::from_be_bytes(co64.payload[4..8].try_into().unwrap()) as usize;
        (0..n).map(|i| u64::from_be_bytes(co64.payload[8 + i * 8..16 + i * 8].try_into().unwrap()) as usize).collect()
    };
    let n_stsc = u32::from_be_bytes(stsc.payload[4..8].try_into().unwrap()) as usize;
    let stsc_entries: Vec<(usize, usize)> = (0..n_stsc)
        .map(|i| {
            let o = 8 + i * 12;
            (
                u32::from_be_bytes(stsc.payload[o..o + 4].try_into().unwrap()) as usize,
                u32::from_be_bytes(stsc.payload[o + 4..o + 8].try_into().unwrap()) as usize,
            )
        })
        .collect();

    let (mut out, mut s_idx) = (Vec::with_capacity(n_samples), 0usize);
    for (ci, &chunk_off) in offsets.iter().enumerate() {
        let spc = stsc_entries.iter().rev().find(|(first, _)| *first <= ci + 1).unwrap().1;
        let mut cursor = chunk_off;
        for _ in 0..spc {
            let sz = sizes[s_idx];
            out.push(mp4[cursor..cursor + sz].to_vec());
            cursor += sz;
            s_idx += 1;
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p25_scale_duration_invariants(d1 in any::<u64>(), d2 in any::<u64>(), from_ts in any::<u32>(), to_ts in any::<u32>()) {
        prop_assert_eq!(scale_duration(d1, from_ts, from_ts), d1);
        prop_assert_eq!(scale_duration(d1, 0, to_ts), d1);
        prop_assert_eq!(scale_duration(d1, from_ts, 0), d1);
        let (lo, hi) = if d1 <= d2 { (d1, d2) } else { (d2, d1) };
        prop_assert!(scale_duration(lo, from_ts, to_ts) <= scale_duration(hi, from_ts, to_ts));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn p25_randomized_fmp4_defrag_mux_invariants(
        base_secs in 0u64..100,
        v_frags in prop::collection::vec(
            prop::collection::vec((1000u32..6000, prop::collection::vec(any::<u8>(), 4..=48)), 1..=3),
            1..=3,
        ),
        a_frags in prop::collection::vec(
            prop::collection::vec((512u32..2048, prop::collection::vec(any::<u8>(), 4..=32)), 1..=3),
            1..=3,
        ),
    ) {
        let (v_ts, a_ts) = (90_000u32, 48_000u32);
        let v_bytes = build_synthetic_fmp4(b"vide", b"avc1", 1000, v_ts, base_secs * v_ts as u64, &v_frags);
        let a_bytes = build_synthetic_fmp4(b"soun", b"mp4a", 1000, a_ts, base_secs * a_ts as u64, &a_frags);

        let mut out = Vec::new();
        let written = mux_fmp4_readers(&mut Cursor::new(&v_bytes), &mut Cursor::new(&a_bytes), &mut out).unwrap();
        prop_assert_eq!(written, out.len() as u64);

        let top = parse_boxes(&out).unwrap();
        let types: Vec<&[u8; 4]> = top.iter().map(|b| &b.box_type).collect();
        prop_assert_eq!(types, vec![b"ftyp", b"moov", b"mdat"]);

        let summary = inspect_mp4_tracks_reader(&mut Cursor::new(&out)).unwrap();
        prop_assert!(summary.has_video && summary.has_audio && !summary.is_fragmented && summary.track_count == 2);

        let moov_kids = parse_boxes(&top[1].payload).unwrap();
        prop_assert!(moov_kids.iter().all(|b| &b.box_type != b"mvex"));
        let traks: Vec<&Mp4Box> = moov_kids.iter().filter(|b| &b.box_type == b"trak").collect();
        prop_assert_eq!(traks.len(), 2);

        let exp_v: Vec<Vec<u8>> = v_frags.iter().flatten().map(|(_, b)| b.clone()).collect();
        let exp_a: Vec<Vec<u8>> = a_frags.iter().flatten().map(|(_, b)| b.clone()).collect();
        prop_assert_eq!(read_standard_track_samples(&out, traks[0]), exp_v);
        prop_assert_eq!(read_standard_track_samples(&out, traks[1]), exp_a);

        let mvhd = moov_kids.iter().find(|b| &b.box_type == b"mvhd").unwrap();
        let mvhd_dur = if mvhd.payload[0] == 1 {
            u64::from_be_bytes(mvhd.payload[24..32].try_into().unwrap())
        } else {
            u32::from_be_bytes(mvhd.payload[16..20].try_into().unwrap()) as u64
        };
        let v_ms = scale_duration(v_frags.iter().flatten().map(|(d, _)| *d as u64).sum(), v_ts, 1000);
        let a_ms = scale_duration(a_frags.iter().flatten().map(|(d, _)| *d as u64).sum(), a_ts, 1000);
        prop_assert!(mvhd_dur <= v_ms.max(a_ms) + 50, "mvhd_dur={mvhd_dur}ms leaked tfdt base offset");
    }
}
