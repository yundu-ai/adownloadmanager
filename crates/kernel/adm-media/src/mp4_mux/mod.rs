//! Pure-Rust ISO-BMFF (fMP4 / DASH MP4 & regular MP4) lossless track muxer — zero FFmpeg required.
//!
//! Supports:
//! 1. Fragmented MP4 (fMP4 / DASH / MSE) video + audio muxing with `mehd` preservation,
//!    `tfhd.base_data_offset` relocation, and `tfdt` time-based fragment interleaving.
//! 2. Regular non-fragmented MP4 (`stco`/`co64`) video + audio muxing with automatic `co64`
//!    upgrade and constant-RAM streaming `mdat` copies.
//! 3. Lightweight track inspection (`inspect_mp4_tracks`) to detect whether a video already
//!    carries an audio track before pairing/muxing.

mod defrag;
mod fmp4;
mod inspect;
mod regular;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

pub use inspect::{Mp4TrackSummary, inspect_mp4_tracks, inspect_mp4_tracks_reader, scale_duration};
pub(crate) use inspect::{
    read_mvhd_timescale_duration, rewrite_mvhd_header, rewrite_trak_id_and_timescale,
    select_trak_by_handler, trak_id, trak_timescale,
};

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use thiserror::Error;

pub(crate) const STREAM_COPY_BUF: usize = 64 * 1024;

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
pub(crate) struct BoxSpan {
    pub(crate) box_type: [u8; 4],
    pub(crate) box_offset: u64,
    pub(crate) header_len: u64,
    pub(crate) box_len: u64,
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
                return Err(Mp4MuxError::Malformed("truncated 64-bit box header".into()));
            }
            let size64 = u64::from_be_bytes(data[pos + 8..pos + 16].try_into().unwrap());
            let Ok(box_len) = usize::try_from(size64) else {
                return Err(Mp4MuxError::Malformed(format!(
                    "box length overflow at offset {pos}"
                )));
            };
            (16usize, box_len)
        } else if size32 == 0 {
            (8usize, data.len() - pos)
        } else {
            (8usize, size32 as usize)
        };

        let Some(end) = pos.checked_add(box_len) else {
            return Err(Mp4MuxError::Malformed(format!(
                "box length overflow at offset {pos}"
            )));
        };
        if box_len < header_len || end > data.len() {
            return Err(Mp4MuxError::Malformed(format!(
                "invalid box length {box_len} at offset {pos} (remaining {})",
                data.len() - pos
            )));
        }
        boxes.push(Mp4Box {
            box_type,
            payload: data[pos + header_len..end].to_vec(),
        });
        pos = end;
    }
    Ok(boxes)
}

pub(crate) fn scan_top_level_boxes<R: Read + Seek>(
    reader: &mut R,
) -> Result<Vec<BoxSpan>, Mp4MuxError> {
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
                return Err(Mp4MuxError::Malformed("truncated 64-bit box header".into()));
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

pub(crate) fn read_box_from_span<R: Read + Seek>(
    reader: &mut R,
    span: BoxSpan,
) -> Result<Mp4Box, Mp4MuxError> {
    let payload_len = (span.box_len - span.header_len) as usize;
    reader.seek(SeekFrom::Start(span.box_offset + span.header_len))?;
    let mut payload = vec![0u8; payload_len];
    reader.read_exact(&mut payload)?;
    Ok(Mp4Box {
        box_type: span.box_type,
        payload,
    })
}

pub(crate) fn mdat_header_len(payload_len: u64) -> u64 {
    if 8u64 + payload_len <= u32::MAX as u64 {
        8
    } else {
        16
    }
}

pub(crate) fn write_box_header<W: Write>(
    out: &mut W,
    box_type: [u8; 4],
    payload_len: u64,
) -> io::Result<u64> {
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

pub(crate) fn copy_mdat_span<R: Read + Seek, W: Write>(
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

pub(crate) fn serialize_children(children: &[Mp4Box]) -> Vec<u8> {
    let mut out = Vec::new();
    for b in children {
        out.extend_from_slice(&b.serialize());
    }
    out
}

/// Stream-mux separate MP4/fMP4 video and audio readers into `out` without loading `mdat`
/// payloads into memory. Automatically handles both fragmented (fMP4) and regular (non-fragmented)
/// ISO-BMFF inputs; returns an error on mixed/unsupported layouts so FFmpeg fallback can take over.
pub fn mux_fmp4_readers<RV: Read + Seek, RA: Read + Seek, W: Write>(
    video: &mut RV,
    audio: &mut RA,
    out: &mut W,
) -> Result<u64, Mp4MuxError> {
    let v_spans = scan_top_level_boxes(video)?;
    let a_spans = scan_top_level_boxes(audio)?;
    let v_has_moof = v_spans.iter().any(|s| &s.box_type == b"moof");
    let a_has_moof = a_spans.iter().any(|s| &s.box_type == b"moof");

    match (v_has_moof, a_has_moof) {
        (true, true) => {
            if let Some(written) =
                defrag::try_defrag_mux_readers(video, audio, &v_spans, &a_spans, out)?
            {
                return Ok(written);
            }
            fmp4::mux_fragmented_readers(video, audio, &v_spans, &a_spans, out)
        }
        (false, false) => regular::mux_regular_mp4_readers(video, audio, &v_spans, &a_spans, out),
        _ => Err(Mp4MuxError::Malformed(
            "cannot pure-Rust mux mixed fragmented and non-fragmented MP4 inputs".into(),
        )),
    }
}

/// Stream-mux MP4/fMP4 video and audio disk files into `output_path` using constant payload RAM.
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

/// Losslessly mux an MP4/fMP4 video byte slice and audio byte slice into one MP4.
pub fn mux_fmp4_tracks(video_mp4: &[u8], audio_mp4: &[u8]) -> Result<Vec<u8>, Mp4MuxError> {
    let mut v_cur = Cursor::new(video_mp4);
    let mut a_cur = Cursor::new(audio_mp4);
    let mut out = Vec::with_capacity(video_mp4.len() + audio_mp4.len());
    mux_fmp4_readers(&mut v_cur, &mut a_cur, &mut out)?;
    Ok(out)
}
