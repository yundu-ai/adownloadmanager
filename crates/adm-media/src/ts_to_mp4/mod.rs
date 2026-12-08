//! Pure-Rust MPEG-TS -> MP4 (ISO-BMFF) lossless remuxer — zero FFmpeg required.

mod adts;
mod h264;
mod mp4_writer;

use std::collections::HashMap;
use thiserror::Error;

use crate::ts_demux::{find_ts_sync, ElementaryStreamType, TS_PACKET_SIZE, TS_SYNC_BYTE};

#[derive(Debug, Error)]
pub enum TsToMp4Error {
    #[error("invalid MPEG-TS stream: {0}")]
    InvalidTs(String),
    #[error("no supported H.264 or AAC tracks found in MPEG-TS")]
    NoSupportedTracks,
    #[error("missing H.264 SPS/PPS parameter sets")]
    MissingSpsPps,
}

#[derive(Debug, Clone)]
pub(crate) struct PesUnit {
    pub pts: Option<u64>,
    pub dts: Option<u64>,
    pub payload: Vec<u8>,
}

/// Convert an MPEG-TS byte stream (H.264 and/or ADTS AAC) into a lossless faststart MP4 file.
pub fn convert_ts_to_mp4(ts_data: &[u8]) -> Result<Vec<u8>, TsToMp4Error> {
    let (video_pes, audio_pes) = demux_ts_pes(ts_data)?;

    let video_track = if !video_pes.is_empty() {
        Some(h264::build_video_track_data(&video_pes)?)
    } else {
        None
    };

    let audio_track = if !audio_pes.is_empty() {
        adts::build_audio_track_data(&audio_pes)
    } else {
        None
    };

    if video_track.is_none() && audio_track.is_none() {
        return Err(TsToMp4Error::NoSupportedTracks);
    }

    Ok(mp4_writer::assemble_mp4(
        video_track.as_ref(),
        audio_track.as_ref(),
    ))
}

fn demux_ts_pes(data: &[u8]) -> Result<(Vec<PesUnit>, Vec<PesUnit>), TsToMp4Error> {
    let start = find_ts_sync(data)
        .ok_or_else(|| TsToMp4Error::InvalidTs("no 0x47 sync byte found".into()))?;
    let aligned = &data[start..];

    let mut pmt_pid: Option<u16> = None;
    let mut video_pid: Option<u16> = None;
    let mut audio_pid: Option<u16> = None;

    let mut pending_pes: HashMap<u16, Vec<u8>> = HashMap::new();
    let mut video_units = Vec::new();
    let mut audio_units = Vec::new();

    for pkt in aligned.chunks_exact(TS_PACKET_SIZE) {
        if pkt[0] != TS_SYNC_BYTE {
            continue;
        }
        let pusi = (pkt[1] & 0x40) != 0;
        let pid = (((pkt[1] & 0x1F) as u16) << 8) | (pkt[2] as u16);
        let afc = (pkt[3] >> 4) & 0x03;
        if (afc & 0x01) == 0 {
            continue;
        }
        let mut off = 4usize;
        if (afc & 0x02) != 0 {
            off += 1 + pkt[4] as usize;
        }
        if off >= TS_PACKET_SIZE {
            continue;
        }
        let payload = &pkt[off..];

        if pid == 0x0000 && pusi {
            if let Some(p) = parse_pat_pid(payload) {
                pmt_pid = Some(p);
            }
            continue;
        }

        if Some(pid) == pmt_pid && pusi {
            for (es_pid, st) in parse_pmt_entries(payload) {
                match st {
                    ElementaryStreamType::H264 if video_pid.is_none() => video_pid = Some(es_pid),
                    ElementaryStreamType::AacAdts if audio_pid.is_none() => audio_pid = Some(es_pid),
                    _ => {}
                }
            }
            continue;
        }

        if Some(pid) == video_pid || Some(pid) == audio_pid {
            if pusi {
                if let Some(raw) = pending_pes.remove(&pid) {
                    if let Some(unit) = parse_pes_unit(&raw) {
                        if Some(pid) == video_pid {
                            video_units.push(unit);
                        } else {
                            audio_units.push(unit);
                        }
                    }
                }
                pending_pes.insert(pid, payload.to_vec());
            } else if let Some(buf) = pending_pes.get_mut(&pid) {
                buf.extend_from_slice(payload);
            }
        }
    }

    if let Some(vp) = video_pid {
        if let Some(raw) = pending_pes.remove(&vp) {
            if let Some(unit) = parse_pes_unit(&raw) {
                video_units.push(unit);
            }
        }
    }
    if let Some(ap) = audio_pid {
        if let Some(raw) = pending_pes.remove(&ap) {
            if let Some(unit) = parse_pes_unit(&raw) {
                audio_units.push(unit);
            }
        }
    }

    Ok((video_units, audio_units))
}

fn parse_pat_pid(payload: &[u8]) -> Option<u16> {
    let ptr = *payload.first()? as usize;
    let sec = payload.get(1 + ptr..)?;
    if sec.len() < 12 || sec[0] != 0x00 {
        return None;
    }
    let section_len = (((sec[1] & 0x0F) as usize) << 8) | (sec[2] as usize);
    let end = (3 + section_len).saturating_sub(4).min(sec.len());
    let mut pos = 8;
    while pos + 4 <= end {
        let prog = u16::from_be_bytes([sec[pos], sec[pos + 1]]);
        let pid = (((sec[pos + 2] & 0x1F) as u16) << 8) | (sec[pos + 3] as u16);
        if prog != 0 {
            return Some(pid);
        }
        pos += 4;
    }
    None
}

fn parse_pmt_entries(payload: &[u8]) -> Vec<(u16, ElementaryStreamType)> {
    let mut out = Vec::new();
    let Some(&ptr) = payload.first() else {
        return out;
    };
    let Some(sec) = payload.get(1 + ptr as usize..) else {
        return out;
    };
    if sec.len() < 12 || sec[0] != 0x02 {
        return out;
    }
    let section_len = (((sec[1] & 0x0F) as usize) << 8) | (sec[2] as usize);
    let prog_info_len = (((sec[10] & 0x0F) as usize) << 8) | (sec[11] as usize);
    let end = (3 + section_len).saturating_sub(4).min(sec.len());
    let mut pos = 12 + prog_info_len;
    while pos + 5 <= end {
        let st = sec[pos];
        let pid = (((sec[pos + 1] & 0x1F) as u16) << 8) | (sec[pos + 2] as u16);
        let es_info_len = (((sec[pos + 3] & 0x0F) as usize) << 8) | (sec[pos + 4] as usize);
        out.push((pid, ElementaryStreamType::from_pmt_type(st)));
        pos += 5 + es_info_len;
    }
    out
}

fn parse_pes_unit(raw: &[u8]) -> Option<PesUnit> {
    if raw.len() < 9 || raw[0] != 0 || raw[1] != 0 || raw[2] != 1 {
        return None;
    }
    let pts_dts_flags = (raw[7] >> 6) & 0x03;
    let hdr_len = raw[8] as usize;
    let payload_start = 9 + hdr_len;
    if payload_start > raw.len() {
        return None;
    }
    let pts = if (pts_dts_flags == 0x02 || pts_dts_flags == 0x03) && raw.len() >= 14 {
        decode_90khz_ts(&raw[9..14])
    } else {
        None
    };
    let dts = if pts_dts_flags == 0x03 && raw.len() >= 19 {
        decode_90khz_ts(&raw[14..19])
    } else {
        pts
    };
    Some(PesUnit {
        pts,
        dts,
        payload: raw[payload_start..].to_vec(),
    })
}

fn decode_90khz_ts(b: &[u8]) -> Option<u64> {
    if b.len() < 5 {
        return None;
    }
    Some(
        (((b[0] as u64 & 0x0E) >> 1) << 30)
            | ((b[1] as u64) << 22)
            | (((b[2] as u64 & 0xFE) >> 1) << 15)
            | ((b[3] as u64) << 7)
            | ((b[4] as u64 & 0xFE) >> 1),
    )
}
