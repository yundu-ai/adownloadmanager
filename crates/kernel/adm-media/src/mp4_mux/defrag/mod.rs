//! Pure-Rust lossless fMP4 -> standard interleaved faststart MP4 remuxer.

mod extract;
mod tables;

#[cfg(test)]
mod tests;

use std::io::{Read, Seek, SeekFrom, Write};
use std::ops::Range;

use super::{
    BoxSpan, Mp4Box, Mp4MuxError, STREAM_COPY_BUF, mdat_header_len, parse_boxes,
    read_box_from_span, read_mvhd_timescale_duration, rewrite_mvhd_header, select_trak_by_handler,
    serialize_children, write_box_header,
};

use extract::{SampleRec, extract_track_samples};
use tables::{
    StandardTrakBuild, build_standard_ftyp, normalize_track_pts_and_edits, rebuild_standard_trak,
};

const CHUNK_WINDOW_US: u64 = 500_000;
const ORIGIN_RESET_THRESHOLD_SECS: f64 = 1.0;

struct ChunkPlan {
    is_video: bool,
    start_us: u64,
    sample_range: Range<usize>,
    byte_len: u64,
}

fn plan_track_chunks(samples: &[SampleRec], timescale: u32, is_video: bool) -> Vec<ChunkPlan> {
    let mut chunks = Vec::new();
    let mut idx = 0usize;
    let mut cur_dts = 0u64;
    while idx < samples.len() {
        let start = idx;
        let start_us = ((cur_dts as u128 * 1_000_000) / timescale as u128) as u64;
        let mut window_dur = 0u64;
        let mut byte_len = 0u64;
        while idx < samples.len() {
            let s = samples[idx];
            window_dur += s.duration as u64;
            byte_len += s.size as u64;
            cur_dts += s.duration as u64;
            idx += 1;
            let elapsed_us = ((window_dur as u128 * 1_000_000) / timescale as u128) as u64;
            if elapsed_us >= CHUNK_WINDOW_US {
                break;
            }
        }
        chunks.push(ChunkPlan {
            is_video,
            start_us,
            sample_range: start..idx,
            byte_len,
        });
    }
    chunks
}

fn copy_samples<R: Read + Seek, W: Write>(
    reader: &mut R,
    samples: &[SampleRec],
    out: &mut W,
    buf: &mut [u8],
) -> Result<(), Mp4MuxError> {
    let mut idx = 0usize;
    while idx < samples.len() {
        let start_off = samples[idx].file_offset;
        let mut run_len = samples[idx].size as u64;
        idx += 1;
        while idx < samples.len() && samples[idx].file_offset == start_off + run_len {
            run_len += samples[idx].size as u64;
            idx += 1;
        }
        reader.seek(SeekFrom::Start(start_off))?;
        let mut rem = run_len;
        while rem > 0 {
            let n_want = (rem as usize).min(buf.len());
            let n = reader.read(&mut buf[..n_want])?;
            if n == 0 {
                return Err(Mp4MuxError::Malformed(
                    "unexpected EOF reading sample data".into(),
                ));
            }
            out.write_all(&buf[..n])?;
            rem -= n as u64;
        }
    }
    Ok(())
}

/// Attempt to losslessly de-fragment two fMP4 tracks into a standard interleaved faststart MP4.
/// Returns `Ok(None)` when inputs lack complete sample tables (`stsd`/`trun`) so callers fall back cleanly.
pub(crate) fn try_defrag_mux_readers<RV: Read + Seek, RA: Read + Seek, W: Write>(
    video: &mut RV,
    audio: &mut RA,
    v_spans: &[BoxSpan],
    a_spans: &[BoxSpan],
    out: &mut W,
) -> Result<Option<u64>, Mp4MuxError> {
    let v_file_len = video.seek(SeekFrom::End(0))?;
    let a_file_len = audio.seek(SeekFrom::End(0))?;
    let Some(v_moov_span) = v_spans.iter().copied().find(|b| &b.box_type == b"moov") else {
        return Ok(None);
    };
    let Some(a_moov_span) = a_spans.iter().copied().find(|b| &b.box_type == b"moov") else {
        return Ok(None);
    };
    let v_moov = read_box_from_span(video, v_moov_span)?;
    let a_moov = read_box_from_span(audio, a_moov_span)?;
    let v_moov_kids = parse_boxes(&v_moov.payload)?;
    let a_moov_kids = parse_boxes(&a_moov.payload)?;

    let Some(v_mvhd) = v_moov_kids.iter().find(|b| &b.box_type == b"mvhd") else {
        return Ok(None);
    };
    let a_mvhd = a_moov_kids.iter().find(|b| &b.box_type == b"mvhd");
    let (v_movie_ts, _) = read_mvhd_timescale_duration(v_mvhd).unwrap_or((1000, 0));
    let (a_movie_ts, _) = a_mvhd
        .and_then(read_mvhd_timescale_duration)
        .unwrap_or((v_movie_ts, 0));
    let out_movie_ts = v_movie_ts.max(1000);

    let Some(v_trak) = select_trak_by_handler(&v_moov_kids, b"vide") else {
        return Ok(None);
    };
    let Some(a_trak) = select_trak_by_handler(&a_moov_kids, b"soun") else {
        return Ok(None);
    };

    let Some(mut v_ext) = extract_track_samples(video, v_spans, v_file_len, v_trak, &v_moov_kids)?
    else {
        return Ok(None);
    };
    let Some(mut a_ext) = extract_track_samples(audio, a_spans, a_file_len, a_trak, &a_moov_kids)?
    else {
        return Ok(None);
    };

    let v_start_sec = v_ext.first_tfdt as f64 / v_ext.timescale as f64;
    let a_start_sec = a_ext.first_tfdt as f64 / a_ext.timescale as f64;
    let (v_delay_ticks, a_delay_ticks) =
        if (v_start_sec - a_start_sec).abs() <= ORIGIN_RESET_THRESHOLD_SECS {
            let base = v_start_sec.min(a_start_sec);
            (
                ((v_start_sec - base) * out_movie_ts as f64).round() as u64,
                ((a_start_sec - base) * out_movie_ts as f64).round() as u64,
            )
        } else {
            (0, 0)
        };

    let (v_edts, v_tkhd_dur) =
        normalize_track_pts_and_edits(&mut v_ext, v_movie_ts, out_movie_ts, v_delay_ticks);
    let (a_edts, a_tkhd_dur) =
        normalize_track_pts_and_edits(&mut a_ext, a_movie_ts, out_movie_ts, a_delay_ticks);
    let combined_dur = v_tkhd_dur.max(a_tkhd_dur);

    let mut mvhd_box = rewrite_mvhd_header(v_mvhd, 3, Some(combined_dur))?;
    if out_movie_ts != v_movie_ts {
        if mvhd_box.payload[0] == 1 && mvhd_box.payload.len() >= 24 {
            mvhd_box.payload[20..24].copy_from_slice(&out_movie_ts.to_be_bytes());
        } else if mvhd_box.payload[0] == 0 && mvhd_box.payload.len() >= 16 {
            mvhd_box.payload[12..16].copy_from_slice(&out_movie_ts.to_be_bytes());
        }
    }

    let v_chunks = plan_track_chunks(&v_ext.samples, v_ext.timescale, true);
    let a_chunks = plan_track_chunks(&a_ext.samples, a_ext.timescale, false);
    let mut merged_chunks = Vec::with_capacity(v_chunks.len() + a_chunks.len());
    let (mut vi, mut ai) = (0usize, 0usize);
    while vi < v_chunks.len() || ai < a_chunks.len() {
        let take_v = match (v_chunks.get(vi), a_chunks.get(ai)) {
            (Some(vc), Some(ac)) => vc.start_us <= ac.start_us,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => break,
        };
        let src = if take_v {
            let c = &v_chunks[vi];
            vi += 1;
            c
        } else {
            let c = &a_chunks[ai];
            ai += 1;
            c
        };
        merged_chunks.push(ChunkPlan {
            is_video: src.is_video,
            start_us: src.start_us,
            sample_range: src.sample_range.clone(),
            byte_len: src.byte_len,
        });
    }

    let mut total_mdat_payload = 0u64;
    let mut v_rel_offsets = Vec::with_capacity(v_chunks.len());
    let mut a_rel_offsets = Vec::with_capacity(a_chunks.len());
    let mut v_counts = Vec::with_capacity(v_chunks.len());
    let mut a_counts = Vec::with_capacity(a_chunks.len());
    for ch in &merged_chunks {
        if ch.is_video {
            v_rel_offsets.push(total_mdat_payload);
            v_counts.push(ch.sample_range.len() as u32);
        } else {
            a_rel_offsets.push(total_mdat_payload);
            a_counts.push(ch.sample_range.len() as u32);
        }
        total_mdat_payload += ch.byte_len;
    }

    let ftyp_bytes = build_standard_ftyp(v_ext.codec_brand).serialize();
    let mdat_hdr = mdat_header_len(total_mdat_payload);

    let mut est_moov_len = 0u64;
    let final_moov_bytes = loop {
        let mdat_data_start = ftyp_bytes.len() as u64 + est_moov_len + mdat_hdr;
        let v_offs: Vec<u64> = v_rel_offsets.iter().map(|&r| mdat_data_start + r).collect();
        let a_offs: Vec<u64> = a_rel_offsets.iter().map(|&r| mdat_data_start + r).collect();
        let v_box = rebuild_standard_trak(&StandardTrakBuild {
            orig_trak: v_trak,
            track_id: 1,
            tkhd_dur: v_tkhd_dur,
            edts_box: v_edts.as_ref(),
            track: &v_ext,
            is_video: true,
            chunk_counts: &v_counts,
            chunk_offsets: &v_offs,
        })?;
        let a_box = rebuild_standard_trak(&StandardTrakBuild {
            orig_trak: a_trak,
            track_id: 2,
            tkhd_dur: a_tkhd_dur,
            edts_box: a_edts.as_ref(),
            track: &a_ext,
            is_video: false,
            chunk_counts: &a_counts,
            chunk_offsets: &a_offs,
        })?;
        let moov_bytes = Mp4Box::new(
            *b"moov",
            serialize_children(&[mvhd_box.clone(), v_box, a_box]),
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
    written += write_box_header(out, *b"mdat", total_mdat_payload)?;

    let mut copy_buf = vec![0u8; STREAM_COPY_BUF];
    for ch in &merged_chunks {
        if ch.is_video {
            copy_samples(
                video,
                &v_ext.samples[ch.sample_range.clone()],
                out,
                &mut copy_buf,
            )?;
        } else {
            copy_samples(
                audio,
                &a_ext.samples[ch.sample_range.clone()],
                out,
                &mut copy_buf,
            )?;
        }
        written += ch.byte_len;
    }
    Ok(Some(written))
}
