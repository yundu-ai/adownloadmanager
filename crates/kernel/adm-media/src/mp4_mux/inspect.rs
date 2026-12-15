//! ISO-BMFF track metadata inspection and movie/track timescale rewriting helpers.

use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

use super::{
    Mp4Box, Mp4MuxError, STREAM_COPY_BUF, parse_boxes, read_box_from_span, scan_top_level_boxes,
    serialize_children,
};

/// Summary of tracks discovered inside an ISO-BMFF container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mp4TrackSummary {
    pub has_video: bool,
    pub has_audio: bool,
    pub is_fragmented: bool,
    pub track_count: usize,
}

pub(crate) fn trak_handler_type(trak: &Mp4Box) -> Option<[u8; 4]> {
    let trak_children = parse_boxes(&trak.payload).ok()?;
    let mdia = trak_children.iter().find(|b| &b.box_type == b"mdia")?;
    let mdia_children = parse_boxes(&mdia.payload).ok()?;
    let hdlr = mdia_children.iter().find(|b| &b.box_type == b"hdlr")?;
    if hdlr.payload.len() < 12 {
        return None;
    }
    hdlr.payload[8..12].try_into().ok()
}

pub(crate) fn trak_timescale(trak: &Mp4Box) -> Option<u32> {
    let trak_children = parse_boxes(&trak.payload).ok()?;
    let mdia = trak_children.iter().find(|b| &b.box_type == b"mdia")?;
    let mdia_children = parse_boxes(&mdia.payload).ok()?;
    let mdhd = mdia_children.iter().find(|b| &b.box_type == b"mdhd")?;
    if mdhd.payload.is_empty() {
        return None;
    }
    let off = if mdhd.payload[0] == 1 { 20 } else { 12 };
    if mdhd.payload.len() < off + 4 {
        return None;
    }
    let ts = u32::from_be_bytes(mdhd.payload[off..off + 4].try_into().ok()?);
    (ts > 0).then_some(ts)
}

pub(crate) fn trak_id(trak: &Mp4Box) -> Option<u32> {
    let trak_children = parse_boxes(&trak.payload).ok()?;
    let tkhd = trak_children.iter().find(|b| &b.box_type == b"tkhd")?;
    if tkhd.payload.is_empty() {
        return None;
    }
    let off = if tkhd.payload[0] == 1 { 20 } else { 12 };
    if tkhd.payload.len() < off + 4 {
        return None;
    }
    Some(u32::from_be_bytes(
        tkhd.payload[off..off + 4].try_into().ok()?,
    ))
}

pub(crate) fn select_trak_by_handler<'a>(
    moov_children: &'a [Mp4Box],
    preferred_handler: &[u8; 4],
) -> Option<&'a Mp4Box> {
    moov_children
        .iter()
        .filter(|b| &b.box_type == b"trak")
        .find(|t| trak_handler_type(t).as_ref() == Some(preferred_handler))
        .or_else(|| moov_children.iter().find(|b| &b.box_type == b"trak"))
}

pub(crate) fn read_mvhd_timescale_duration(mvhd: &Mp4Box) -> Option<(u32, u64)> {
    if mvhd.payload.is_empty() {
        return None;
    }
    if mvhd.payload[0] == 1 {
        if mvhd.payload.len() < 32 {
            return None;
        }
        let ts = u32::from_be_bytes(mvhd.payload[20..24].try_into().ok()?);
        let dur = u64::from_be_bytes(mvhd.payload[24..32].try_into().ok()?);
        Some((ts, dur))
    } else {
        if mvhd.payload.len() < 20 {
            return None;
        }
        let ts = u32::from_be_bytes(mvhd.payload[12..16].try_into().ok()?);
        let dur = u32::from_be_bytes(mvhd.payload[16..20].try_into().ok()?) as u64;
        Some((ts, dur))
    }
}

pub(crate) fn scale_duration(dur: u64, from_ts: u32, to_ts: u32) -> u64 {
    if from_ts == 0 || to_ts == 0 || from_ts == to_ts {
        return dur;
    }
    let num = (dur as u128)
        .saturating_mul(to_ts as u128)
        .saturating_add((from_ts as u128) / 2);
    (num / from_ts as u128).min(u64::MAX as u128) as u64
}

pub(crate) fn rewrite_mvhd_header(
    mvhd: &Mp4Box,
    next_id: u32,
    new_duration: Option<u64>,
) -> Result<Mp4Box, Mp4MuxError> {
    let mut payload = mvhd.payload.clone();
    if payload.len() < 20 {
        return Err(Mp4MuxError::Malformed("mvhd too short".into()));
    }
    if let Some(dur) = new_duration {
        if payload[0] == 1 {
            if payload.len() >= 32 {
                payload[24..32].copy_from_slice(&dur.to_be_bytes());
            }
        } else {
            let clamped = dur.min(u32::MAX as u64) as u32;
            payload[16..20].copy_from_slice(&clamped.to_be_bytes());
        }
    }
    let len = payload.len();
    payload[len - 4..len].copy_from_slice(&next_id.to_be_bytes());
    Ok(Mp4Box::new(*b"mvhd", payload))
}

/// Rewrite `tkhd.track_ID` and optionally scale `tkhd.duration` / `elst.segment_duration`
/// when audio and video movies use different `mvhd` timescales.
pub(crate) fn rewrite_trak_id_and_timescale(
    trak: &Mp4Box,
    new_track_id: u32,
    rescale_movie_ts: Option<(u32, u32)>,
) -> Result<Mp4Box, Mp4MuxError> {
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

            if let Some((from_ts, to_ts)) = rescale_movie_ts {
                if from_ts != to_ts && from_ts > 0 && to_ts > 0 {
                    if version == 1 && child.payload.len() >= 36 {
                        let d = u64::from_be_bytes(child.payload[28..36].try_into().unwrap());
                        let scaled = scale_duration(d, from_ts, to_ts);
                        child.payload[28..36].copy_from_slice(&scaled.to_be_bytes());
                    } else if version == 0 && child.payload.len() >= 24 {
                        let d =
                            u32::from_be_bytes(child.payload[20..24].try_into().unwrap()) as u64;
                        let scaled = scale_duration(d, from_ts, to_ts).min(u32::MAX as u64) as u32;
                        child.payload[20..24].copy_from_slice(&scaled.to_be_bytes());
                    }
                }
            }
        } else if &child.box_type == b"edts" {
            if let Some((from_ts, to_ts)) = rescale_movie_ts {
                if from_ts != to_ts && from_ts > 0 && to_ts > 0 {
                    child.payload = rescale_edts_payload(&child.payload, from_ts, to_ts)?;
                }
            }
        }
    }
    Ok(Mp4Box::new(*b"trak", serialize_children(&children)))
}

fn rescale_edts_payload(payload: &[u8], from_ts: u32, to_ts: u32) -> Result<Vec<u8>, Mp4MuxError> {
    let mut children = parse_boxes(payload)?;
    for child in &mut children {
        if &child.box_type == b"elst" && child.payload.len() >= 8 {
            let version = child.payload[0];
            let count = u32::from_be_bytes(child.payload[4..8].try_into().unwrap()) as usize;
            let entry_size = if version == 1 { 20 } else { 12 };
            for i in 0..count {
                let off = 8 + i * entry_size;
                if off + entry_size > child.payload.len() {
                    break;
                }
                if version == 1 {
                    let seg_dur =
                        u64::from_be_bytes(child.payload[off..off + 8].try_into().unwrap());
                    if seg_dur != 0 && seg_dur != u64::MAX {
                        let scaled = scale_duration(seg_dur, from_ts, to_ts);
                        child.payload[off..off + 8].copy_from_slice(&scaled.to_be_bytes());
                    }
                } else {
                    let seg_dur =
                        u32::from_be_bytes(child.payload[off..off + 4].try_into().unwrap()) as u64;
                    if seg_dur != 0 && seg_dur != u32::MAX as u64 {
                        let scaled =
                            scale_duration(seg_dur, from_ts, to_ts).min(u32::MAX as u64) as u32;
                        child.payload[off..off + 4].copy_from_slice(&scaled.to_be_bytes());
                    }
                }
            }
        }
    }
    Ok(serialize_children(&children))
}

/// Inspect an MP4/fMP4 file on disk and report whether it carries video and/or audio tracks.
pub fn inspect_mp4_tracks(path: &Path) -> Result<Mp4TrackSummary, Mp4MuxError> {
    let mut reader = BufReader::with_capacity(STREAM_COPY_BUF, File::open(path)?);
    inspect_mp4_tracks_reader(&mut reader)
}

/// Inspect an MP4/fMP4 reader and report whether it carries video and/or audio tracks.
pub fn inspect_mp4_tracks_reader<R: Read + Seek>(
    reader: &mut R,
) -> Result<Mp4TrackSummary, Mp4MuxError> {
    let spans = scan_top_level_boxes(reader)?;
    let is_fragmented = spans.iter().any(|s| &s.box_type == b"moof");
    let moov_span = spans
        .iter()
        .copied()
        .find(|s| &s.box_type == b"moov")
        .ok_or(Mp4MuxError::MissingBox("moov"))?;
    let moov = read_box_from_span(reader, moov_span)?;
    let children = parse_boxes(&moov.payload)?;

    let mut summary = Mp4TrackSummary {
        has_video: false,
        has_audio: false,
        is_fragmented,
        track_count: 0,
    };
    for child in &children {
        if &child.box_type == b"trak" {
            summary.track_count += 1;
            match trak_handler_type(child).as_ref() {
                Some(b"vide") => summary.has_video = true,
                Some(b"soun") => summary.has_audio = true,
                _ => {}
            }
        }
    }
    Ok(summary)
}
