use super::*;
use crate::mp4_mux::parse_boxes;

fn encode_pts(pts: u64) -> [u8; 5] {
    [
        0x21 | (((pts >> 30) as u8 & 0x07) << 1),
        (pts >> 22) as u8,
        0x01 | (((pts >> 15) as u8 & 0x7F) << 1),
        (pts >> 7) as u8,
        0x01 | (((pts as u8) & 0x7F) << 1),
    ]
}

fn packetize_pes(pid: u16, stream_id: u8, pts: u64, es_payload: &[u8]) -> Vec<u8> {
    let mut pes = Vec::with_capacity(14 + es_payload.len());
    pes.extend_from_slice(&[0x00, 0x00, 0x01, stream_id, 0x00, 0x00, 0x80, 0x80, 0x05]);
    pes.extend_from_slice(&encode_pts(pts));
    pes.extend_from_slice(es_payload);

    let mut ts = Vec::new();
    let mut first = true;
    let mut offset = 0usize;
    let mut cc = 0u8;
    while offset < pes.len() {
        let mut pkt = vec![0xFFu8; TS_PACKET_SIZE];
        pkt[0] = TS_SYNC_BYTE;
        pkt[1] = (if first { 0x40 } else { 0x00 }) | ((pid >> 8) as u8 & 0x1F);
        pkt[2] = (pid & 0xFF) as u8;
        let remain = pes.len() - offset;
        let max_payload = TS_PACKET_SIZE - 4;
        if remain >= max_payload {
            pkt[3] = 0x10 | (cc & 0x0F);
            pkt[4..].copy_from_slice(&pes[offset..offset + max_payload]);
            offset += max_payload;
        } else {
            // Use adaptation field stuffing to pad the final TS packet to 188 bytes.
            let stuff = max_payload - remain;
            pkt[3] = 0x30 | (cc & 0x0F);
            if stuff == 1 {
                pkt[4] = 0;
                pkt[5..5 + remain].copy_from_slice(&pes[offset..]);
            } else {
                pkt[4] = (stuff - 1) as u8;
                pkt[5] = 0x00;
                pkt[4 + stuff..4 + stuff + remain].copy_from_slice(&pes[offset..]);
            }
            offset += remain;
        }
        cc = cc.wrapping_add(1);
        first = false;
        ts.extend_from_slice(&pkt);
    }
    ts
}

fn make_pat_pmt(video_st: u8, audio_st: Option<u8>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pat = vec![0xFFu8; TS_PACKET_SIZE];
    pat[0] = TS_SYNC_BYTE;
    pat[1] = 0x40;
    pat[2] = 0x00;
    pat[3] = 0x10;
    pat[4] = 0x00;
    pat[5] = 0x00;
    pat[6] = 0xB0;
    pat[7] = 13;
    pat[8..13].copy_from_slice(&[0x00, 0x01, 0xC1, 0x00, 0x00]);
    pat[13..17].copy_from_slice(&[0x00, 0x01, 0xE1, 0x00]);
    out.extend_from_slice(&pat);

    let mut pmt = vec![0xFFu8; TS_PACKET_SIZE];
    pmt[0] = TS_SYNC_BYTE;
    pmt[1] = 0x41;
    pmt[2] = 0x00;
    pmt[3] = 0x10;
    pmt[4] = 0x00;
    pmt[5] = 0x02;
    pmt[6] = 0xB0;
    let es_len = if audio_st.is_some() { 10u8 } else { 5u8 };
    pmt[7] = 9 + es_len + 4;
    pmt[8..17].copy_from_slice(&[0x00, 0x01, 0xC1, 0x00, 0x00, 0xE1, 0x01, 0xF0, 0x00]);
    pmt[17..22].copy_from_slice(&[video_st, 0xE1, 0x01, 0xF0, 0x00]);
    if let Some(ast) = audio_st {
        pmt[22..27].copy_from_slice(&[ast, 0xE1, 0x02, 0xF0, 0x00]);
    }
    out.extend_from_slice(&pmt);
    out
}

fn make_adts_frame(raw_aac: &[u8]) -> Vec<u8> {
    let frame_len = 7 + raw_aac.len();
    let mut hdr = [0u8; 7];
    hdr[0] = 0xFF;
    hdr[1] = 0xF1; // MPEG-4, no CRC
    hdr[2] = (1 << 6) | (4 << 2); // AAC-LC (profile=1), 44100Hz (idx=4), channel bit 2=0
    hdr[3] = (2 << 6) | (((frame_len >> 11) as u8) & 0x03); // stereo (2 ch)
    hdr[4] = ((frame_len >> 3) & 0xFF) as u8;
    hdr[5] = (((frame_len & 0x07) as u8) << 5) | 0x1F;
    hdr[6] = 0xFC;
    let mut out = Vec::with_capacity(frame_len);
    out.extend_from_slice(&hdr);
    out.extend_from_slice(raw_aac);
    out
}

fn build_synthetic_h264_aac_ts(video_frames: usize, audio_frames: usize) -> Vec<u8> {
    let mut ts = make_pat_pmt(0x1B, Some(0x0F));
    // Valid baseline 320x240 H.264 SPS & PPS NALUs (without start codes).
    let sps = [0x67u8, 0x42, 0xC0, 0x1E, 0xD9, 0x00, 0xA0, 0x47, 0xFE, 0xB8];
    let pps = [0x68u8, 0xCE, 0x38, 0x80];

    for i in 0..video_frames {
        let mut es = Vec::new();
        if i == 0 {
            es.extend_from_slice(&[0, 0, 0, 1]);
            es.extend_from_slice(&sps);
            es.extend_from_slice(&[0, 0, 0, 1]);
            es.extend_from_slice(&pps);
            es.extend_from_slice(&[0, 0, 0, 1, 0x65]); // IDR
            es.extend_from_slice(&vec![0xAB; 2500]);
        } else {
            es.extend_from_slice(&[0, 0, 0, 1, 0x41]); // Non-IDR
            es.extend_from_slice(&vec![(i % 250) as u8; 1800]);
        }
        ts.extend_from_slice(&packetize_pes(0x0101, 0xE0, 90_000 + i as u64 * 3000, &es));
    }

    for i in 0..audio_frames {
        let raw = vec![(0xC0u8).wrapping_add((i % 32) as u8); 128];
        let adts = make_adts_frame(&raw);
        ts.extend_from_slice(&packetize_pes(0x0102, 0xC0, 90_000 + i as u64 * 2090, &adts));
    }

    ts
}

#[test]
fn streaming_file_ts_to_mp4_matches_slice_and_cleans_temp_files() {
    let ts_data = build_synthetic_h264_aac_ts(48, 30); // >100 KiB TS spanning multiple 64 KiB reads
    assert!(ts_data.len() > TS_IO_BUF);

    let tmp = std::env::temp_dir().join(format!("adm_ts2mp4_stream_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let in_path = tmp.join("input.ts");
    let out_path = tmp.join("out.mp4");
    std::fs::write(&in_path, &ts_data).unwrap();

    let written = convert_ts_file_to_mp4(&in_path, &out_path).unwrap();
    let file_mp4 = std::fs::read(&out_path).unwrap();
    assert_eq!(written, file_mp4.len() as u64);

    let mem_mp4 = convert_ts_to_mp4(&ts_data).unwrap();
    assert_eq!(file_mp4, mem_mp4);

    // Verify faststart box layout: ftyp -> moov -> mdat with 2 tracks.
    let top = parse_boxes(&file_mp4).unwrap();
    let types: Vec<&[u8; 4]> = top.iter().map(|b| &b.box_type).collect();
    assert_eq!(types, vec![b"ftyp", b"moov", b"mdat"]);
    let moov_children = parse_boxes(&top[1].payload).unwrap();
    let traks = moov_children
        .iter()
        .filter(|b| &b.box_type == b"trak")
        .count();
    assert_eq!(traks, 2);

    // Verify no temporary sample files were left behind.
    let leftover: Vec<_> = std::fs::read_dir(&tmp)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(leftover.is_empty(), "temp files leaked: {leftover:?}");

    let _ = std::fs::remove_dir_all(&tmp);
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    /// P-24: `build_mdhd` emits v0 for durations fitting in u32 and v1 (64-bit) above u32::MAX
    /// with exact timescale and zero duration truncation.
    #[test]
    fn p24_build_mdhd_version_and_exact_duration(
        timescale in proptest::prelude::any::<u32>(),
        duration in proptest::prelude::prop_oneof![
            0u64..=(u32::MAX as u64),
            ((u32::MAX as u64) + 1)..=u64::MAX,
        ],
    ) {
        let raw = mp4_writer::build_mdhd(timescale, duration);
        let boxes = parse_boxes(&raw).expect("valid mdhd box");
        proptest::prop_assert_eq!(boxes.len(), 1);
        proptest::prop_assert_eq!(&boxes[0].box_type, b"mdhd");
        let p = &boxes[0].payload;

        if duration <= u32::MAX as u64 {
            proptest::prop_assert_eq!(p[0], 0);
            proptest::prop_assert_eq!(p.len(), 24);
            let parsed_ts = u32::from_be_bytes(p[12..16].try_into().unwrap());
            let parsed_dur = u32::from_be_bytes(p[16..20].try_into().unwrap()) as u64;
            proptest::prop_assert_eq!(parsed_ts, timescale);
            proptest::prop_assert_eq!(parsed_dur, duration);
        } else {
            proptest::prop_assert_eq!(p[0], 1);
            proptest::prop_assert_eq!(p.len(), 36);
            let parsed_ts = u32::from_be_bytes(p[20..24].try_into().unwrap());
            let parsed_dur = u64::from_be_bytes(p[24..32].try_into().unwrap());
            proptest::prop_assert_eq!(parsed_ts, timescale);
            proptest::prop_assert_eq!(parsed_dur, duration);
        }
    }
}
