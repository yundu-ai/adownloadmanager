//! Pure-Rust ISO-BMFF (fMP4 / DASH MP4) lossless track muxer — zero FFmpeg required.
//!
//! Performs container-level ISO-BMFF box surgery to merge separate video (`init_v.mp4` +
//! `seg_v*.m4s`) and audio (`init_a.mp4` + `seg_a*.m4s`) streams into a single valid MP4.
//!
//! File-based entry points (`mux_fmp4_files` / `mux_fmp4_readers`) stream `mdat` payloads
//! directly from disk via bounded fixed-size copies so multi-GB videos use O(1) payload RAM.

#[cfg(test)]
#[path = "mp4_mux_tests.rs"]
mod tests;

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use thiserror::Error;

const STREAM_COPY_BUF: usize = 64 * 1024;

#[derive(Debug, Error)]
pub enum Mp4MuxError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("malformed ISO-BMFF box: {0}")]
    Malformed(String),
    #[error("missing required box '{0}'")]
    MissingBox(&'static str),
}

#[derive(Debug, Clone)]
pub struct Mp4Box {
    pub box_type: [u8; 4],
    pub payload: Vec<u8>,
}

impl Mp4Box {
    pub fn new(box_type: [u8; 4], payload: Vec<u8>) -> Self {
        Self { box_type, payload }
    }

    pub fn serialize(&self) -> Vec<u8> {
        let total = 8u64 + self.payload.len() as u64;
        if total <= u32::MAX as u64 {
            let mut out = Vec::with_capacity(total as usize);
            out.extend_from_slice(&(total as u32).to_be_bytes());
            out.extend_from_slice(&self.box_type);
            out.extend_from_slice(&self.payload);
            out
        } else {
            let total64 = 16u64 + self.payload.len() as u64;
            let mut out = Vec::with_capacity(total64 as usize);
            out.extend_from_slice(&1u32.to_be_bytes());
            out.extend_from_slice(&self.box_type);
            out.extend_from_slice(&total64.to_be_bytes());
            out.extend_from_slice(&self.payload);
            out
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct BoxSpan {
    box_type: [u8; 4],
    box_offset: u64,
    header_len: u64,
    box_len: u64,
}

/// Parse a flat sequence of ISO-BMFF boxes from `data`.
pub fn parse_boxes(data: &[u8]) -> Result<Vec<Mp4Box>, Mp4MuxError> {
    let mut boxes = Vec::new();
    let mut pos = 0usize;
    while pos < data.len() {
        if pos + 8 > data.len() {
            return Err(Mp4MuxError::Malformed(format!(
                "truncated box header at offset {pos}"
            )));
        }
        let size32 = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as u64;
        let box_type: [u8; 4] = data[pos + 4..pos + 8].try_into().unwrap();
        let (header_len, box_len) = if size32 == 1 {
            if pos + 16 > data.len() {
                return Err(Mp4MuxError::Malformed(
                    "truncated 64-bit box header".into(),
                ));
            }
            let size64 = u64::from_be_bytes(data[pos + 8..pos + 16].try_into().unwrap());
            (16usize, size64 as usize)
        } else if size32 == 0 {
            (8usize, data.len() - pos)
        } else {
            (8usize, size32 as usize)
        };

        if box_len < header_len || pos + box_len > data.len() {
            return Err(Mp4MuxError::Malformed(format!(
                "invalid box length {box_len} at offset {pos} (remaining {})",
                data.len() - pos
            )));
        }
        boxes.push(Mp4Box {
            box_type,
            payload: data[pos + header_len..pos + box_len].to_vec(),
        });
        pos += box_len;
    }
    Ok(boxes)
}

fn scan_top_level_boxes<R: Read + Seek>(reader: &mut R) -> Result<Vec<BoxSpan>, Mp4MuxError> {
    let total_len = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(0))?;
    let mut spans = Vec::new();
    let mut pos = 0u64;
    let mut hdr = [0u8; 8];
    let mut ext = [0u8; 8];

    while pos < total_len {
        if pos + 8 > total_len {
            return Err(Mp4MuxError::Malformed(format!(
                "truncated box header at offset {pos}"
            )));
        }
        reader.read_exact(&mut hdr)?;
        let size32 = u32::from_be_bytes(hdr[0..4].try_into().unwrap()) as u64;
        let box_type: [u8; 4] = hdr[4..8].try_into().unwrap();
        let (header_len, box_len) = if size32 == 1 {
            if pos + 16 > total_len {
                return Err(Mp4MuxError::Malformed(
                    "truncated 64-bit box header".into(),
                ));
            }
            reader.read_exact(&mut ext)?;
            (16u64, u64::from_be_bytes(ext))
        } else if size32 == 0 {
            (8u64, total_len - pos)
        } else {
            (8u64, size32)
        };

        let Some(next_pos) = pos.checked_add(box_len) else {
            return Err(Mp4MuxError::Malformed(format!(
                "box length overflow at offset {pos}"
            )));
        };
        if box_len < header_len || next_pos > total_len {
            return Err(Mp4MuxError::Malformed(format!(
                "invalid box length {box_len} at offset {pos} (remaining {})",
                total_len - pos
            )));
        }
        spans.push(BoxSpan {
            box_type,
            box_offset: pos,
            header_len,
            box_len,
        });
        pos = next_pos;
        reader.seek(SeekFrom::Start(pos))?;
    }
    Ok(spans)
}

fn read_box_from_span<R: Read + Seek>(reader: &mut R, span: BoxSpan) -> Result<Mp4Box, Mp4MuxError> {
    let payload_len = (span.box_len - span.header_len) as usize;
    reader.seek(SeekFrom::Start(span.box_offset + span.header_len))?;
    let mut payload = vec![0u8; payload_len];
    reader.read_exact(&mut payload)?;
    Ok(Mp4Box {
        box_type: span.box_type,
        payload,
    })
}

fn write_box_header<W: Write>(out: &mut W, box_type: [u8; 4], payload_len: u64) -> io::Result<u64> {
    let total = 8u64 + payload_len;
    if total <= u32::MAX as u64 {
        out.write_all(&(total as u32).to_be_bytes())?;
        out.write_all(&box_type)?;
        Ok(8)
    } else {
        let total64 = 16u64 + payload_len;
        out.write_all(&1u32.to_be_bytes())?;
        out.write_all(&box_type)?;
        out.write_all(&total64.to_be_bytes())?;
        Ok(16)
    }
}

fn copy_mdat_span<R: Read + Seek, W: Write>(
    reader: &mut R,
    span: BoxSpan,
    out: &mut W,
    buf: &mut [u8],
) -> Result<u64, Mp4MuxError> {
    let payload_len = span.box_len - span.header_len;
    let hdr_len = write_box_header(out, *b"mdat", payload_len)?;
    reader.seek(SeekFrom::Start(span.box_offset + span.header_len))?;
    let mut remaining = payload_len;
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = reader.read(&mut buf[..to_read])?;
        if n == 0 {
            return Err(Mp4MuxError::Malformed(format!(
                "unexpected EOF inside mdat ({remaining} bytes remaining)"
            )));
        }
        out.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    Ok(hdr_len + payload_len)
}

fn serialize_children(children: &[Mp4Box]) -> Vec<u8> {
    let mut out = Vec::new();
    for b in children {
        out.extend_from_slice(&b.serialize());
    }
    out
}

/// Rewrite `tkhd.track_ID` inside a `trak` box.
fn rewrite_trak_id(trak: &Mp4Box, new_track_id: u32) -> Result<Mp4Box, Mp4MuxError> {
    let mut children = parse_boxes(&trak.payload)?;
    for child in &mut children {
        if &child.box_type == b"tkhd" {
            if child.payload.len() < 4 {
                return Err(Mp4MuxError::Malformed("tkhd too short".into()));
            }
            let version = child.payload[0];
            let id_off = if version == 1 { 20 } else { 12 };
            if child.payload.len() < id_off + 4 {
                return Err(Mp4MuxError::Malformed(
                    "tkhd truncated before track_ID".into(),
                ));
            }
            child.payload[id_off..id_off + 4].copy_from_slice(&new_track_id.to_be_bytes());
        }
    }
    Ok(Mp4Box::new(*b"trak", serialize_children(&children)))
}

/// Rewrite `mvhd.next_track_ID`.
fn rewrite_mvhd_next_track_id(mvhd: &Mp4Box, next_id: u32) -> Result<Mp4Box, Mp4MuxError> {
    let mut payload = mvhd.payload.clone();
    if payload.len() < 4 {
        return Err(Mp4MuxError::Malformed("mvhd too short".into()));
    }
    let len = payload.len();
    payload[len - 4..len].copy_from_slice(&next_id.to_be_bytes());
    Ok(Mp4Box::new(*b"mvhd", payload))
}

/// Extract or synthesize a `trex` box for `track_id` from a `moov` box's `mvex`.
fn extract_or_default_trex(
    moov_children: &[Mp4Box],
    new_track_id: u32,
) -> Result<Mp4Box, Mp4MuxError> {
    if let Some(mvex) = moov_children.iter().find(|b| &b.box_type == b"mvex") {
        let mvex_children = parse_boxes(&mvex.payload)?;
        if let Some(trex) = mvex_children.iter().find(|b| &b.box_type == b"trex") {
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

/// Rewrite `mfhd.sequence_number` and `traf -> tfhd.track_ID` inside a `moof` box.
fn rewrite_moof(moof: &Mp4Box, track_id: u32, seq_num: u32) -> Result<Mp4Box, Mp4MuxError> {
    let mut children = parse_boxes(&moof.payload)?;
    for child in &mut children {
        if &child.box_type == b"mfhd" && child.payload.len() >= 8 {
            child.payload[4..8].copy_from_slice(&seq_num.to_be_bytes());
        } else if &child.box_type == b"traf" {
            let mut traf_children = parse_boxes(&child.payload)?;
            for tc in &mut traf_children {
                if &tc.box_type == b"tfhd" && tc.payload.len() >= 8 {
                    tc.payload[4..8].copy_from_slice(&track_id.to_be_bytes());
                }
            }
            child.payload = serialize_children(&traf_children);
        }
    }
    Ok(Mp4Box::new(*b"moof", serialize_children(&children)))
}

fn extract_fragment_spans(spans: &[BoxSpan]) -> Vec<(BoxSpan, BoxSpan)> {
    let mut frags = Vec::new();
    let mut pending_moof: Option<BoxSpan> = None;
    for &span in spans {
        if &span.box_type == b"moof" {
            pending_moof = Some(span);
        } else if &span.box_type == b"mdat" {
            if let Some(moof) = pending_moof.take() {
                frags.push((moof, span));
            }
        }
    }
    frags
}

/// Stream-mux fragmented MP4 video and audio readers directly into `out` without loading `mdat`
/// payloads into memory. Returns the total number of bytes written.
pub fn mux_fmp4_readers<RV: Read + Seek, RA: Read + Seek, W: Write>(
    video: &mut RV,
    audio: &mut RA,
    out: &mut W,
) -> Result<u64, Mp4MuxError> {
    let v_spans = scan_top_level_boxes(video)?;
    let a_spans = scan_top_level_boxes(audio)?;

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

    let mvhd = v_moov_children
        .iter()
        .find(|b| &b.box_type == b"mvhd")
        .ok_or(Mp4MuxError::MissingBox("mvhd"))?;
    let v_trak = v_moov_children
        .iter()
        .find(|b| &b.box_type == b"trak")
        .ok_or(Mp4MuxError::MissingBox("video trak"))?;
    let a_trak = a_moov_children
        .iter()
        .find(|b| &b.box_type == b"trak")
        .ok_or(Mp4MuxError::MissingBox("audio trak"))?;

    let combined_mvhd = rewrite_mvhd_next_track_id(mvhd, 3)?;
    let v_trak_1 = rewrite_trak_id(v_trak, 1)?;
    let a_trak_2 = rewrite_trak_id(a_trak, 2)?;
    let v_trex_1 = extract_or_default_trex(&v_moov_children, 1)?;
    let a_trex_2 = extract_or_default_trex(&a_moov_children, 2)?;
    let combined_mvex = Mp4Box::new(*b"mvex", serialize_children(&[v_trex_1, a_trex_2]));
    let combined_moov = Mp4Box::new(
        *b"moov",
        serialize_children(&[combined_mvhd, v_trak_1, a_trak_2, combined_mvex]),
    );

    let v_frags = extract_fragment_spans(&v_spans);
    let a_frags = extract_fragment_spans(&a_spans);

    let ftyp_bytes = ftyp.serialize();
    let moov_bytes = combined_moov.serialize();
    out.write_all(&ftyp_bytes)?;
    out.write_all(&moov_bytes)?;
    let mut written = (ftyp_bytes.len() + moov_bytes.len()) as u64;

    let mut copy_buf = vec![0u8; STREAM_COPY_BUF];
    let max_len = v_frags.len().max(a_frags.len());
    let mut seq = 1u32;
    for i in 0..max_len {
        if let Some(&(moof_span, mdat_span)) = v_frags.get(i) {
            let moof = read_box_from_span(video, moof_span)?;
            let rewritten = rewrite_moof(&moof, 1, seq)?.serialize();
            out.write_all(&rewritten)?;
            written += rewritten.len() as u64;
            written += copy_mdat_span(video, mdat_span, out, &mut copy_buf)?;
            seq += 1;
        }
        if let Some(&(moof_span, mdat_span)) = a_frags.get(i) {
            let moof = read_box_from_span(audio, moof_span)?;
            let rewritten = rewrite_moof(&moof, 2, seq)?.serialize();
            out.write_all(&rewritten)?;
            written += rewritten.len() as u64;
            written += copy_mdat_span(audio, mdat_span, out, &mut copy_buf)?;
            seq += 1;
        }
    }

    Ok(written)
}

/// Stream-mux fragmented MP4 video and audio disk files into `output_path` using constant payload RAM.
pub fn mux_fmp4_files(
    video_path: &Path,
    audio_path: &Path,
    output_path: &Path,
) -> Result<u64, Mp4MuxError> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let mut v_reader = BufReader::with_capacity(STREAM_COPY_BUF, File::open(video_path)?);
    let mut a_reader = BufReader::with_capacity(STREAM_COPY_BUF, File::open(audio_path)?);
    let out_file = File::create(output_path)?;
    let mut writer = BufWriter::with_capacity(STREAM_COPY_BUF, out_file);
    match mux_fmp4_readers(&mut v_reader, &mut a_reader, &mut writer) {
        Ok(total) => {
            writer.flush()?;
            Ok(total)
        }
        Err(e) => {
            drop(writer);
            let _ = std::fs::remove_file(output_path);
            Err(e)
        }
    }
}

/// Losslessly mux a fragmented MP4 (fMP4 / DASH) video stream and audio stream into one MP4.
///
/// Both inputs may be concatenated `init.mp4 + seg1.m4s + seg2.m4s...` byte slices.
pub fn mux_fmp4_tracks(video_fmp4: &[u8], audio_fmp4: &[u8]) -> Result<Vec<u8>, Mp4MuxError> {
    let mut v_cur = Cursor::new(video_fmp4);
    let mut a_cur = Cursor::new(audio_fmp4);
    let mut out = Vec::with_capacity(video_fmp4.len() + audio_fmp4.len());
    mux_fmp4_readers(&mut v_cur, &mut a_cur, &mut out)?;
    Ok(out)
}
