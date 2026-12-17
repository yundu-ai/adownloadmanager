//! Fragmented ISO-BMFF (fMP4 / DASH / MSE) video + audio track muxer.

use std::io::{Read, Seek, Write};

use super::{
    BoxSpan, Mp4Box, Mp4MuxError, STREAM_COPY_BUF, copy_mdat_span, mdat_header_len, parse_boxes,
    read_box_from_span, read_mvhd_timescale_duration, rewrite_mvhd_header,
    rewrite_trak_id_and_timescale, scale_duration, select_trak_by_handler, serialize_children,
    trak_id, trak_timescale,
};

struct FragmentEntry {
    moof_span: BoxSpan,
    mdat_span: BoxSpan,
    decode_time: Option<u64>,
}

fn extract_or_default_trex(
    moov_children: &[Mp4Box],
    original_track_id: Option<u32>,
    new_track_id: u32,
) -> Result<Mp4Box, Mp4MuxError> {
    if let Some(mvex) = moov_children.iter().find(|b| &b.box_type == b"mvex") {
        let mvex_children = parse_boxes(&mvex.payload)?;
        let matching = original_track_id.and_then(|orig_id| {
            mvex_children.iter().find(|b| {
                &b.box_type == b"trex"
                    && b.payload.len() >= 8
                    && u32::from_be_bytes(b.payload[4..8].try_into().unwrap()) == orig_id
            })
        });
        if let Some(trex) =
            matching.or_else(|| mvex_children.iter().find(|b| &b.box_type == b"trex"))
        {
            let mut payload = trex.payload.clone();
            if payload.len() >= 8 {
                payload[4..8].copy_from_slice(&new_track_id.to_be_bytes());
                return Ok(Mp4Box::new(*b"trex", payload));
            }
        }
    }
    let mut payload = vec![0u8; 24];
    payload[4..8].copy_from_slice(&new_track_id.to_be_bytes());
    payload[8..12].copy_from_slice(&1u32.to_be_bytes());
    Ok(Mp4Box::new(*b"trex", payload))
}

fn read_mehd_duration(moov_children: &[Mp4Box]) -> Option<(Mp4Box, u64)> {
    let mvex = moov_children.iter().find(|b| &b.box_type == b"mvex")?;
    let mvex_children = parse_boxes(&mvex.payload).ok()?;
    let mehd = mvex_children.into_iter().find(|b| &b.box_type == b"mehd")?;
    if mehd.payload.len() < 8 {
        return None;
    }
    let dur = if mehd.payload[0] == 1 {
        if mehd.payload.len() < 12 {
            return None;
        }
        u64::from_be_bytes(mehd.payload[4..12].try_into().ok()?)
    } else {
        u32::from_be_bytes(mehd.payload[4..8].try_into().ok()?) as u64
    };
    Some((mehd, dur))
}

fn build_combined_mehd(
    v_moov_children: &[Mp4Box],
    a_moov_children: &[Mp4Box],
    v_movie_ts: u32,
    a_movie_ts: u32,
) -> Option<Mp4Box> {
    let v_mehd = read_mehd_duration(v_moov_children);
    let a_mehd = read_mehd_duration(a_moov_children);
    match (v_mehd, a_mehd) {
        (Some((mut box_v, v_dur)), Some((_, a_dur))) => {
            let scaled_a = scale_duration(a_dur, a_movie_ts, v_movie_ts);
            let max_dur = v_dur.max(scaled_a);
            if box_v.payload[0] == 1 && box_v.payload.len() >= 12 {
                box_v.payload[4..12].copy_from_slice(&max_dur.to_be_bytes());
            } else if box_v.payload.len() >= 8 {
                box_v.payload[4..8]
                    .copy_from_slice(&(max_dur.min(u32::MAX as u64) as u32).to_be_bytes());
            }
            Some(box_v)
        }
        (Some((box_v, _)), None) => Some(box_v),
        (None, Some((mut box_a, a_dur))) => {
            let scaled_a = scale_duration(a_dur, a_movie_ts, v_movie_ts);
            if box_a.payload[0] == 1 && box_a.payload.len() >= 12 {
                box_a.payload[4..12].copy_from_slice(&scaled_a.to_be_bytes());
            } else if box_a.payload.len() >= 8 {
                box_a.payload[4..8]
                    .copy_from_slice(&(scaled_a.min(u32::MAX as u64) as u32).to_be_bytes());
            }
            Some(box_a)
        }
        (None, None) => None,
    }
}

fn extract_moof_decode_time(moof: &Mp4Box) -> Option<u64> {
    let children = parse_boxes(&moof.payload).ok()?;
    let traf = children.iter().find(|b| &b.box_type == b"traf")?;
    let traf_children = parse_boxes(&traf.payload).ok()?;
    let tfdt = traf_children.iter().find(|b| &b.box_type == b"tfdt")?;
    if tfdt.payload.len() < 8 {
        return None;
    }
    if tfdt.payload[0] == 1 {
        if tfdt.payload.len() < 12 {
            return None;
        }
        Some(u64::from_be_bytes(tfdt.payload[4..12].try_into().ok()?))
    } else {
        Some(u32::from_be_bytes(tfdt.payload[4..8].try_into().ok()?) as u64)
    }
}

/// Rewrite `mfhd.sequence_number`, `traf -> tfhd.track_ID`, optional `tfdt` origin shift,
/// and relocate `tfhd.base_data_offset` (or `trun.data_offset` when `base_data_offset` is absent).
fn rewrite_moof(
    moof: &Mp4Box,
    track_id: u32,
    seq_num: u32,
    mdat_payload_delta: i128,
    trun_data_offset_delta: i128,
    tfdt_subtract: u64,
) -> Result<Mp4Box, Mp4MuxError> {
    let mut children = parse_boxes(&moof.payload)?;
    for child in &mut children {
        if &child.box_type == b"mfhd" && child.payload.len() >= 8 {
            child.payload[4..8].copy_from_slice(&seq_num.to_be_bytes());
        } else if &child.box_type == b"traf" {
            let mut traf_children = parse_boxes(&child.payload)?;
            let has_explicit_bdo = traf_children.iter().any(|tc| {
                &tc.box_type == b"tfhd"
                    && tc.payload.len() >= 16
                    && (u32::from_be_bytes([0, tc.payload[1], tc.payload[2], tc.payload[3]])
                        & 0x000001)
                        != 0
            });
            for tc in &mut traf_children {
                if &tc.box_type == b"tfhd" && tc.payload.len() >= 8 {
                    tc.payload[4..8].copy_from_slice(&track_id.to_be_bytes());
                    let flags =
                        u32::from_be_bytes([0, tc.payload[1], tc.payload[2], tc.payload[3]]);
                    if (flags & 0x000001) != 0 && tc.payload.len() >= 16 {
                        let old_bdo =
                            u64::from_be_bytes(tc.payload[8..16].try_into().unwrap()) as i128;
                        let new_bdo = old_bdo + mdat_payload_delta;
                        if new_bdo < 0 || new_bdo > u64::MAX as i128 {
                            return Err(Mp4MuxError::Malformed(
                                "tfhd base_data_offset relocation out of range".into(),
                            ));
                        }
                        tc.payload[8..16].copy_from_slice(&(new_bdo as u64).to_be_bytes());
                    }
                } else if &tc.box_type == b"tfdt" && tfdt_subtract > 0 && tc.payload.len() >= 8 {
                    if tc.payload[0] == 1 && tc.payload.len() >= 12 {
                        let old_t = u64::from_be_bytes(tc.payload[4..12].try_into().unwrap());
                        let new_t = old_t.saturating_sub(tfdt_subtract);
                        tc.payload[4..12].copy_from_slice(&new_t.to_be_bytes());
                    } else if tc.payload[0] == 0 {
                        let old_t = u32::from_be_bytes(tc.payload[4..8].try_into().unwrap()) as u64;
                        let new_t = old_t.saturating_sub(tfdt_subtract) as u32;
                        tc.payload[4..8].copy_from_slice(&new_t.to_be_bytes());
                    }
                } else if &tc.box_type == b"trun"
                    && !has_explicit_bdo
                    && trun_data_offset_delta != 0
                    && tc.payload.len() >= 12
                {
                    let flags =
                        u32::from_be_bytes([0, tc.payload[1], tc.payload[2], tc.payload[3]]);
                    if (flags & 0x000001) != 0 {
                        let old_off =
                            i32::from_be_bytes(tc.payload[8..12].try_into().unwrap()) as i128;
                        let new_off = i32::try_from(old_off + trun_data_offset_delta).map_err(
                            |_| {
                                Mp4MuxError::Malformed(
                                    "trun data_offset relocation out of range".into(),
                                )
                            },
                        )?;
                        tc.payload[8..12].copy_from_slice(&new_off.to_be_bytes());
                    }
                }
            }
            child.payload = serialize_children(&traf_children);
        }
    }
    Ok(Mp4Box::new(*b"moof", serialize_children(&children)))
}

fn extract_fragment_entries<R: Read + Seek>(
    reader: &mut R,
    spans: &[BoxSpan],
) -> Result<Vec<FragmentEntry>, Mp4MuxError> {
    let mut frags = Vec::new();
    let mut pending_moof: Option<BoxSpan> = None;
    for &span in spans {
        if &span.box_type == b"moof" {
            pending_moof = Some(span);
        } else if &span.box_type == b"mdat" {
            if let Some(moof_span) = pending_moof.take() {
                let moof = read_box_from_span(reader, moof_span)?;
                let decode_time = extract_moof_decode_time(&moof);
                frags.push(FragmentEntry {
                    moof_span,
                    mdat_span: span,
                    decode_time,
                });
            }
        }
    }
    Ok(frags)
}

fn write_fragment<R: Read + Seek, W: Write>(
    reader: &mut R,
    entry: &FragmentEntry,
    track_id: u32,
    seq: u32,
    out_offset: u64,
    tfdt_subtract: u64,
    out: &mut W,
    copy_buf: &mut [u8],
) -> Result<u64, Mp4MuxError> {
    let moof = read_box_from_span(reader, entry.moof_span)?;
    let old_mdat_payload_off = entry.mdat_span.box_offset + entry.mdat_span.header_len;
    let new_mdat_payload_len = entry.mdat_span.box_len - entry.mdat_span.header_len;
    let new_mdat_hdr_len = mdat_header_len(new_mdat_payload_len);

    // A 16-byte 64-bit header on a < 4 GiB box shrinks to 8 bytes upon `Mp4Box::serialize()`.
    let probe = rewrite_moof(&moof, track_id, seq, 0, 0, tfdt_subtract)?.serialize();
    let new_moof_len = probe.len() as u64;
    let new_mdat_payload_off = out_offset + new_moof_len + new_mdat_hdr_len;
    let mdat_delta = new_mdat_payload_off as i128 - old_mdat_payload_off as i128;
    let trun_delta = (new_moof_len + new_mdat_hdr_len) as i128
        - (old_mdat_payload_off as i128 - entry.moof_span.box_offset as i128);

    let rewritten = if mdat_delta == 0 && trun_delta == 0 {
        probe
    } else {
        rewrite_moof(&moof, track_id, seq, mdat_delta, trun_delta, tfdt_subtract)?.serialize()
    };
    out.write_all(&rewritten)?;
    let mut written = rewritten.len() as u64;
    written += copy_mdat_span(reader, entry.mdat_span, out, copy_buf)?;
    Ok(written)
}

pub(crate) fn mux_fragmented_readers<RV: Read + Seek, RA: Read + Seek, W: Write>(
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
            p.extend_from_slice(b"iso5");
            p.extend_from_slice(&512u32.to_be_bytes());
            p.extend_from_slice(b"iso5iso6mp41");
            Mp4Box::new(*b"ftyp", p)
        }
    };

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
    let combined_dur = v_movie_dur.max(scale_duration(a_movie_dur, a_movie_ts, v_movie_ts));

    let v_trak = select_trak_by_handler(&v_moov_children, b"vide")
        .ok_or(Mp4MuxError::MissingBox("video trak"))?;
    let a_trak = select_trak_by_handler(&a_moov_children, b"soun")
        .ok_or(Mp4MuxError::MissingBox("audio trak"))?;

    let v_orig_tid = trak_id(v_trak);
    let a_orig_tid = trak_id(a_trak);
    let v_ts = trak_timescale(v_trak).unwrap_or(1);
    let a_ts = trak_timescale(a_trak).unwrap_or(1);

    let combined_mvhd = rewrite_mvhd_header(v_mvhd, 3, (combined_dur > 0).then_some(combined_dur))?;
    let v_trak_1 = rewrite_trak_id_and_timescale(v_trak, 1, None)?;
    let a_trak_2 = rewrite_trak_id_and_timescale(a_trak, 2, Some((a_movie_ts, v_movie_ts)))?;

    let mut mvex_children = Vec::new();
    if let Some(mehd) =
        build_combined_mehd(&v_moov_children, &a_moov_children, v_movie_ts, a_movie_ts)
    {
        mvex_children.push(mehd);
    }
    mvex_children.push(extract_or_default_trex(&v_moov_children, v_orig_tid, 1)?);
    mvex_children.push(extract_or_default_trex(&a_moov_children, a_orig_tid, 2)?);
    let combined_mvex = Mp4Box::new(*b"mvex", serialize_children(&mvex_children));
    let combined_moov = Mp4Box::new(
        *b"moov",
        serialize_children(&[combined_mvhd, v_trak_1, a_trak_2, combined_mvex]),
    );

    let v_frags = extract_fragment_entries(video, v_spans)?;
    let a_frags = extract_fragment_entries(audio, a_spans)?;
    if v_frags.is_empty() || a_frags.is_empty() {
        return Err(Mp4MuxError::Malformed(
            "fragmented MP4 input has no moof+mdat fragment pairs".into(),
        ));
    }

    let ftyp_bytes = ftyp.serialize();
    let moov_bytes = combined_moov.serialize();
    out.write_all(&ftyp_bytes)?;
    out.write_all(&moov_bytes)?;
    let mut written = (ftyp_bytes.len() + moov_bytes.len()) as u64;

    let mut copy_buf = vec![0u8; STREAM_COPY_BUF];
    let has_tfdt = v_frags.iter().all(|f| f.decode_time.is_some())
        && a_frags.iter().all(|f| f.decode_time.is_some());

    let (v_tfdt_sub, a_tfdt_sub) = if has_tfdt {
        let v0 = v_frags[0].decode_time.unwrap();
        let a0 = a_frags[0].decode_time.unwrap();
        let v_sec = v0 as f64 / v_ts as f64;
        let a_sec = a0 as f64 / a_ts as f64;
        if (v_sec - a_sec).abs() > 1.0 {
            (v0, a0)
        } else {
            (0, 0)
        }
    } else {
        (0, 0)
    };

    let mut seq = 1u32;
    if has_tfdt {
        let (mut vi, mut ai) = (0usize, 0usize);
        while vi < v_frags.len() || ai < a_frags.len() {
            let take_video = match (v_frags.get(vi), a_frags.get(ai)) {
                (Some(vf), Some(af)) => {
                    let vt =
                        (vf.decode_time.unwrap().saturating_sub(v_tfdt_sub)) as u128 * a_ts as u128;
                    let at =
                        (af.decode_time.unwrap().saturating_sub(a_tfdt_sub)) as u128 * v_ts as u128;
                    vt <= at
                }
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            if take_video {
                written += write_fragment(
                    video,
                    &v_frags[vi],
                    1,
                    seq,
                    written,
                    v_tfdt_sub,
                    out,
                    &mut copy_buf,
                )?;
                vi += 1;
            } else {
                written += write_fragment(
                    audio,
                    &a_frags[ai],
                    2,
                    seq,
                    written,
                    a_tfdt_sub,
                    out,
                    &mut copy_buf,
                )?;
                ai += 1;
            }
            seq += 1;
        }
    } else {
        let max_len = v_frags.len().max(a_frags.len());
        for i in 0..max_len {
            if let Some(vf) = v_frags.get(i) {
                written += write_fragment(video, vf, 1, seq, written, 0, out, &mut copy_buf)?;
                seq += 1;
            }
            if let Some(af) = a_frags.get(i) {
                written += write_fragment(audio, af, 2, seq, written, 0, out, &mut copy_buf)?;
                seq += 1;
            }
        }
    }

    Ok(written)
}
