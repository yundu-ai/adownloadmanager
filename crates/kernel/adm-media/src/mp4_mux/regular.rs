//! Regular (non-fragmented, `stco`/`co64`) ISO-BMFF MP4 + MP4/M4A lossless track muxer.

use std::io::{Read, Seek, Write};

use super::{
    BoxSpan, Mp4Box, Mp4MuxError, STREAM_COPY_BUF, copy_mdat_span, mdat_header_len, parse_boxes,
    read_box_from_span, read_mvhd_timescale_duration, rewrite_mvhd_header,
    rewrite_trak_id_and_timescale, scale_duration, select_trak_by_handler, serialize_children,
};

fn find_single_mdat(spans: &[BoxSpan], label: &'static str) -> Result<BoxSpan, Mp4MuxError> {
    let mdats: Vec<BoxSpan> = spans
        .iter()
        .copied()
        .filter(|s| &s.box_type == b"mdat" && s.box_len > s.header_len)
        .collect();
    if mdats.len() != 1 {
        return Err(Mp4MuxError::Malformed(format!(
            "regular MP4 mux requires exactly 1 non-empty {label} mdat box (found {})",
            mdats.len()
        )));
    }
    Ok(mdats[0])
}

/// Shift every chunk offset inside `trak -> mdia -> minf -> stbl -> (stco | co64)` by `delta`,
/// verifying each original offset falls within `[old_mdat_start, old_mdat_end]` and upgrading
/// `stco` to `co64` automatically when any shifted offset exceeds `u32::MAX`.
fn shift_trak_chunk_offsets(
    trak: &Mp4Box,
    old_mdat_start: u64,
    old_mdat_end: u64,
    delta: i128,
) -> Result<Mp4Box, Mp4MuxError> {
    let mut trak_children = parse_boxes(&trak.payload)?;
    let mut found_chunk_table = false;

    for child in &mut trak_children {
        if &child.box_type == b"mdia" {
            let mut mdia_children = parse_boxes(&child.payload)?;
            for mc in &mut mdia_children {
                if &mc.box_type == b"minf" {
                    let mut minf_children = parse_boxes(&mc.payload)?;
                    for minfc in &mut minf_children {
                        if &minfc.box_type == b"stbl" {
                            let mut stbl_children = parse_boxes(&minfc.payload)?;
                            for sc in &mut stbl_children {
                                if &sc.box_type == b"stco" || &sc.box_type == b"co64" {
                                    *sc =
                                        shift_chunk_table(sc, old_mdat_start, old_mdat_end, delta)?;
                                    found_chunk_table = true;
                                }
                            }
                            minfc.payload = serialize_children(&stbl_children);
                        }
                    }
                    mc.payload = serialize_children(&minf_children);
                }
            }
            child.payload = serialize_children(&mdia_children);
        }
    }

    if !found_chunk_table {
        return Err(Mp4MuxError::MissingBox("stco/co64"));
    }
    Ok(Mp4Box::new(*b"trak", serialize_children(&trak_children)))
}

fn shift_chunk_table(
    box_in: &Mp4Box,
    old_mdat_start: u64,
    old_mdat_end: u64,
    delta: i128,
) -> Result<Mp4Box, Mp4MuxError> {
    if box_in.payload.len() < 8 {
        return Err(Mp4MuxError::Malformed("stco/co64 header too short".into()));
    }
    let count = u32::from_be_bytes(box_in.payload[4..8].try_into().unwrap()) as usize;
    let is_64 = &box_in.box_type == b"co64";
    let entry_len = if is_64 { 8 } else { 4 };
    if box_in.payload.len() < 8 + count * entry_len {
        return Err(Mp4MuxError::Malformed("stco/co64 entries truncated".into()));
    }

    let mut new_offsets = Vec::with_capacity(count);
    let mut needs_64 = is_64;
    for i in 0..count {
        let off = 8 + i * entry_len;
        let orig = if is_64 {
            u64::from_be_bytes(box_in.payload[off..off + 8].try_into().unwrap())
        } else {
            u32::from_be_bytes(box_in.payload[off..off + 4].try_into().unwrap()) as u64
        };
        if orig < old_mdat_start || orig > old_mdat_end {
            return Err(Mp4MuxError::Malformed(format!(
                "chunk offset {orig} outside mdat range [{old_mdat_start}, {old_mdat_end}]"
            )));
        }
        let shifted = orig as i128 + delta;
        if shifted < 0 || shifted > u64::MAX as i128 {
            return Err(Mp4MuxError::Malformed(
                "shifted chunk offset overflow".into(),
            ));
        }
        let shifted_u64 = shifted as u64;
        if shifted_u64 > u32::MAX as u64 {
            needs_64 = true;
        }
        new_offsets.push(shifted_u64);
    }

    if needs_64 {
        let mut payload = Vec::with_capacity(8 + count * 8);
        payload.extend_from_slice(&box_in.payload[0..4]);
        payload.extend_from_slice(&(count as u32).to_be_bytes());
        for off in new_offsets {
            payload.extend_from_slice(&off.to_be_bytes());
        }
        Ok(Mp4Box::new(*b"co64", payload))
    } else {
        let mut payload = Vec::with_capacity(8 + count * 4);
        payload.extend_from_slice(&box_in.payload[0..4]);
        payload.extend_from_slice(&(count as u32).to_be_bytes());
        for off in new_offsets {
            payload.extend_from_slice(&(off as u32).to_be_bytes());
        }
        Ok(Mp4Box::new(*b"stco", payload))
    }
}

pub(crate) fn mux_regular_mp4_readers<RV: Read + Seek, RA: Read + Seek, W: Write>(
    video: &mut RV,
    audio: &mut RA,
    v_spans: &[BoxSpan],
    a_spans: &[BoxSpan],
    out: &mut W,
) -> Result<u64, Mp4MuxError> {
    let ftyp = match v_spans.iter().copied().find(|b| &b.box_type == b"ftyp") {
        Some(span) => read_box_from_span(video, span)?,
        None => {
            let mut p = Vec::new();
            p.extend_from_slice(b"isom");
            p.extend_from_slice(&512u32.to_be_bytes());
            p.extend_from_slice(b"isomiso2mp41");
            Mp4Box::new(*b"ftyp", p)
        }
    };

    let v_mdat = find_single_mdat(v_spans, "video")?;
    let a_mdat = find_single_mdat(a_spans, "audio")?;

    let v_moov_span = v_spans
        .iter()
        .copied()
        .find(|b| &b.box_type == b"moov")
        .ok_or(Mp4MuxError::MissingBox("video moov"))?;
    let a_moov_span = a_spans
        .iter()
        .copied()
        .find(|b| &b.box_type == b"moov")
        .ok_or(Mp4MuxError::MissingBox("audio moov"))?;

    let v_moov = read_box_from_span(video, v_moov_span)?;
    let a_moov = read_box_from_span(audio, a_moov_span)?;
    let v_moov_children = parse_boxes(&v_moov.payload)?;
    let a_moov_children = parse_boxes(&a_moov.payload)?;

    let v_mvhd = v_moov_children
        .iter()
        .find(|b| &b.box_type == b"mvhd")
        .ok_or(Mp4MuxError::MissingBox("mvhd"))?;
    let a_mvhd = a_moov_children.iter().find(|b| &b.box_type == b"mvhd");

    let (v_movie_ts, v_movie_dur) = read_mvhd_timescale_duration(v_mvhd).unwrap_or((1000, 0));
    let (a_movie_ts, a_movie_dur) = a_mvhd
        .and_then(read_mvhd_timescale_duration)
        .unwrap_or((v_movie_ts, 0));
    let out_movie_ts = v_movie_ts.max(1000);
    let combined_dur = scale_duration(v_movie_dur, v_movie_ts, out_movie_ts).max(scale_duration(
        a_movie_dur,
        a_movie_ts,
        out_movie_ts,
    ));

    let v_trak = select_trak_by_handler(&v_moov_children, b"vide")
        .ok_or(Mp4MuxError::MissingBox("video trak"))?;
    let a_trak = select_trak_by_handler(&a_moov_children, b"soun")
        .ok_or(Mp4MuxError::MissingBox("audio trak"))?;

    let mut combined_mvhd =
        rewrite_mvhd_header(v_mvhd, 3, (combined_dur > 0).then_some(combined_dur))?;
    if out_movie_ts != v_movie_ts {
        if combined_mvhd.payload[0] == 1 && combined_mvhd.payload.len() >= 24 {
            combined_mvhd.payload[20..24].copy_from_slice(&out_movie_ts.to_be_bytes());
        } else if combined_mvhd.payload[0] == 0 && combined_mvhd.payload.len() >= 16 {
            combined_mvhd.payload[12..16].copy_from_slice(&out_movie_ts.to_be_bytes());
        }
    }
    let v_trak_base = rewrite_trak_id_and_timescale(
        v_trak,
        1,
        (out_movie_ts != v_movie_ts).then_some((v_movie_ts, out_movie_ts)),
    )?;
    let a_trak_base = rewrite_trak_id_and_timescale(a_trak, 2, Some((a_movie_ts, out_movie_ts)))?;

    let ftyp_bytes = ftyp.serialize();
    let v_mdat_payload_len = v_mdat.box_len - v_mdat.header_len;
    let a_mdat_payload_len = a_mdat.box_len - a_mdat.header_len;
    let v_new_hdr = mdat_header_len(v_mdat_payload_len);
    let a_new_hdr = mdat_header_len(a_mdat_payload_len);

    let old_v_start = v_mdat.box_offset + v_mdat.header_len;
    let old_v_end = v_mdat.box_offset + v_mdat.box_len;
    let old_a_start = a_mdat.box_offset + a_mdat.header_len;
    let old_a_end = a_mdat.box_offset + a_mdat.box_len;

    // Converge on exact moov length (usually 1 pass; 2 passes if any stco upgrades to co64).
    let mut est_moov_len = Mp4Box::new(
        *b"moov",
        serialize_children(&[
            combined_mvhd.clone(),
            v_trak_base.clone(),
            a_trak_base.clone(),
        ]),
    )
    .serialize()
    .len() as u64;

    let final_moov_bytes = loop {
        let new_v_payload_off = ftyp_bytes.len() as u64 + est_moov_len + v_new_hdr;
        let new_a_payload_off = new_v_payload_off + v_mdat_payload_len + a_new_hdr;
        let v_delta = new_v_payload_off as i128 - old_v_start as i128;
        let a_delta = new_a_payload_off as i128 - old_a_start as i128;

        let v_trak_shifted =
            shift_trak_chunk_offsets(&v_trak_base, old_v_start, old_v_end, v_delta)?;
        let a_trak_shifted =
            shift_trak_chunk_offsets(&a_trak_base, old_a_start, old_a_end, a_delta)?;
        let moov_bytes = Mp4Box::new(
            *b"moov",
            serialize_children(&[combined_mvhd.clone(), v_trak_shifted, a_trak_shifted]),
        )
        .serialize();
        if moov_bytes.len() as u64 == est_moov_len {
            break moov_bytes;
        }
        est_moov_len = moov_bytes.len() as u64;
    };

    out.write_all(&ftyp_bytes)?;
    out.write_all(&final_moov_bytes)?;
    let mut written = (ftyp_bytes.len() + final_moov_bytes.len()) as u64;

    let mut copy_buf = vec![0u8; STREAM_COPY_BUF];
    written += copy_mdat_span(video, v_mdat, out, &mut copy_buf)?;
    written += copy_mdat_span(audio, a_mdat, out, &mut copy_buf)?;
    Ok(written)
}
