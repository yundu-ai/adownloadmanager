//! Pure-Rust MPEG-TS (ISO/IEC 13818-1) packet, PAT/PMT, and PES parser & demuxer.
//!
//! Used to inspect HLS `.ts` segments, validate packet sync alignment, and extract elementary
//! streams (H.264 / H.265 / ADTS AAC / MP3) with PTS/DTS timing without external dependencies.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const TS_PACKET_SIZE: usize = 188;
pub const TS_SYNC_BYTE: u8 = 0x47;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElementaryStreamType {
    H264,
    H265,
    AacAdts,
    Mp3,
    Unknown(u8),
}

impl ElementaryStreamType {
    pub fn from_pmt_type(stream_type: u8) -> Self {
        match stream_type {
            0x1B => Self::H264,
            0x24 => Self::H265,
            0x0F => Self::AacAdts,
            0x03 | 0x04 => Self::Mp3,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TsStreamSummary {
    pub pid: u16,
    pub stream_type: ElementaryStreamType,
    pub pes_packets: usize,
    pub total_es_bytes: usize,
    pub first_pts_90khz: Option<u64>,
    pub last_pts_90khz: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TsDemuxReport {
    pub total_ts_packets: usize,
    pub pmt_pid: Option<u16>,
    pub streams: Vec<TsStreamSummary>,
}

/// Align raw TS bytes to the first valid `0x47` sync byte (checking stride of 188 bytes).
pub fn find_ts_sync(data: &[u8]) -> Option<usize> {
    for i in 0..data.len().min(TS_PACKET_SIZE * 2) {
        if data[i] == TS_SYNC_BYTE {
            if i + TS_PACKET_SIZE >= data.len() || data[i + TS_PACKET_SIZE] == TS_SYNC_BYTE {
                return Some(i);
            }
        }
    }
    None
}

/// Inspect and demux an MPEG-TS byte stream into PAT/PMT metadata and elementary stream statistics.
pub fn inspect_mpeg_ts(data: &[u8]) -> TsDemuxReport {
    let start = find_ts_sync(data).unwrap_or(0);
    let aligned = &data[start..];

    let mut pmt_pid: Option<u16> = None;
    let mut pid_types: HashMap<u16, ElementaryStreamType> = HashMap::new();
    let mut stats: HashMap<u16, TsStreamSummary> = HashMap::new();
    let mut total_packets = 0usize;

    for pkt in aligned.chunks_exact(TS_PACKET_SIZE) {
        if pkt[0] != TS_SYNC_BYTE {
            continue;
        }
        total_packets += 1;

        let pusi = (pkt[1] & 0x40) != 0;
        let pid = (((pkt[1] & 0x1F) as u16) << 8) | (pkt[2] as u16);
        let afc = (pkt[3] >> 4) & 0x03;

        // AFC bit 0 indicates payload present; bit 1 indicates adaptation field present.
        if (afc & 0x01) == 0 {
            continue;
        }
        let mut off = 4usize;
        if (afc & 0x02) != 0 {
            let af_len = pkt[4] as usize;
            off += 1 + af_len;
        }
        if off >= TS_PACKET_SIZE {
            continue;
        }
        let payload = &pkt[off..];

        if pid == 0x0000 && pusi {
            if let Some(found_pmt) = parse_pat(payload) {
                pmt_pid = Some(found_pmt);
            }
        } else if Some(pid) == pmt_pid && pusi {
            for (es_pid, stype) in parse_pmt(payload) {
                pid_types.insert(es_pid, stype);
                stats.entry(es_pid).or_insert_with(|| TsStreamSummary {
                    pid: es_pid,
                    stream_type: stype,
                    pes_packets: 0,
                    total_es_bytes: 0,
                    first_pts_90khz: None,
                    last_pts_90khz: None,
                });
            }
        } else if let Some(entry) = stats.get_mut(&pid) {
            if pusi && payload.len() >= 9 && payload[0] == 0 && payload[1] == 0 && payload[2] == 1 {
                entry.pes_packets += 1;
                let pts_dts_flags = (payload[7] >> 6) & 0x03;
                let header_data_len = payload[8] as usize;
                if (pts_dts_flags == 0x02 || pts_dts_flags == 0x03) && payload.len() >= 14 {
                    if let Some(pts) = parse_pts(&payload[9..14]) {
                        entry.first_pts_90khz.get_or_insert(pts);
                        entry.last_pts_90khz = Some(pts);
                    }
                }
                let es_start = (9 + header_data_len).min(payload.len());
                entry.total_es_bytes += payload.len() - es_start;
            } else {
                entry.total_es_bytes += payload.len();
            }
        }
    }

    let mut streams: Vec<TsStreamSummary> = stats.into_values().collect();
    streams.sort_by_key(|s| s.pid);
    TsDemuxReport {
        total_ts_packets: total_packets,
        pmt_pid,
        streams,
    }
}

/// Stream-scan the head of an MPEG-TS file (up to 2 MiB in 256 KiB chunks) to discover
/// elementary stream types from its PAT/PMT without loading the entire file into memory.
pub fn inspect_ts_file_stream_types(
    path: &std::path::Path,
) -> std::io::Result<Vec<ElementaryStreamType>> {
    use std::io::Read;
    const CHUNK_SIZE: usize = 256 * 1024;
    const MAX_SCAN_BYTES: usize = 2 * 1024 * 1024;

    let mut file = std::fs::File::open(path)?;
    let mut buf = Vec::with_capacity(CHUNK_SIZE);
    let mut tmp = vec![0u8; CHUNK_SIZE];
    while buf.len() < MAX_SCAN_BYTES {
        let n = file.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        let report = inspect_mpeg_ts(&buf);
        if report.pmt_pid.is_some() && !report.streams.is_empty() {
            return Ok(report.streams.into_iter().map(|s| s.stream_type).collect());
        }
    }
    let report = inspect_mpeg_ts(&buf);
    Ok(report.streams.into_iter().map(|s| s.stream_type).collect())
}

fn parse_pat(payload: &[u8]) -> Option<u16> {
    if payload.is_empty() {
        return None;
    }
    let pointer = payload[0] as usize;
    let sec = payload.get(1 + pointer..)?;
    if sec.len() < 12 || sec[0] != 0x00 {
        return None;
    }
    let section_len = (((sec[1] & 0x0F) as usize) << 8) | (sec[2] as usize);
    let end = (3 + section_len).saturating_sub(4).min(sec.len());
    let mut pos = 8;
    while pos + 4 <= end {
        let prog_num = u16::from_be_bytes([sec[pos], sec[pos + 1]]);
        let pid = (((sec[pos + 2] & 0x1F) as u16) << 8) | (sec[pos + 3] as u16);
        if prog_num != 0 {
            return Some(pid);
        }
        pos += 4;
    }
    None
}

fn parse_pmt(payload: &[u8]) -> Vec<(u16, ElementaryStreamType)> {
    let mut out = Vec::new();
    if payload.is_empty() {
        return out;
    }
    let pointer = payload[0] as usize;
    let Some(sec) = payload.get(1 + pointer..) else {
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
        let stream_type = sec[pos];
        let es_pid = (((sec[pos + 1] & 0x1F) as u16) << 8) | (sec[pos + 2] as u16);
        let es_info_len = (((sec[pos + 3] & 0x0F) as usize) << 8) | (sec[pos + 4] as usize);
        out.push((es_pid, ElementaryStreamType::from_pmt_type(stream_type)));
        pos += 5 + es_info_len;
    }
    out
}

fn parse_pts(b: &[u8]) -> Option<u64> {
    if b.len() < 5 {
        return None;
    }
    let p0 = ((b[0] as u64 & 0x0E) >> 1) << 30;
    let p1 = (b[1] as u64) << 22;
    let p2 = ((b[2] as u64 & 0xFE) >> 1) << 15;
    let p3 = (b[3] as u64) << 7;
    let p4 = (b[4] as u64 & 0xFE) >> 1;
    Some(p0 | p1 | p2 | p3 | p4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_pat_pmt_and_pes_packets() {
        let mut stream = Vec::new();

        // 1. PAT packet (PID 0x0000 -> PMT PID 0x0100)
        let mut pat = vec![0xFFu8; TS_PACKET_SIZE];
        pat[0] = TS_SYNC_BYTE;
        pat[1] = 0x40; // PUSI=1, PID=0
        pat[2] = 0x00;
        pat[3] = 0x10; // payload only
        pat[4] = 0x00; // pointer_field
        pat[5] = 0x00; // table_id PAT
        pat[6] = 0xB0;
        pat[7] = 13; // section_length (5 + 4 + 4 CRC)
        pat[8..13].copy_from_slice(&[0x00, 0x01, 0xC1, 0x00, 0x00]);
        pat[13..17].copy_from_slice(&[0x00, 0x01, 0xE1, 0x00]); // prog 1 -> PID 0x100
        stream.extend_from_slice(&pat);

        // 2. PMT packet (PID 0x0100 -> H.264 on PID 0x0101, AAC on PID 0x0102)
        let mut pmt = vec![0xFFu8; TS_PACKET_SIZE];
        pmt[0] = TS_SYNC_BYTE;
        pmt[1] = 0x41; // PUSI=1, PID=0x0100
        pmt[2] = 0x00;
        pmt[3] = 0x10;
        pmt[4] = 0x00; // pointer_field
        pmt[5] = 0x02; // table_id PMT
        pmt[6] = 0xB0;
        pmt[7] = 23; // section_length (9 + 5 + 5 + 4 CRC)
        pmt[8..17].copy_from_slice(&[0x00, 0x01, 0xC1, 0x00, 0x00, 0xE1, 0x01, 0xF0, 0x00]);
        pmt[17..22].copy_from_slice(&[0x1B, 0xE1, 0x01, 0xF0, 0x00]); // H.264 @ 0x101
        pmt[22..27].copy_from_slice(&[0x0F, 0xE1, 0x02, 0xF0, 0x00]); // AAC @ 0x102
        stream.extend_from_slice(&pmt);

        // 3. PES packet on PID 0x0101 (H.264) with PTS=90000
        let mut pes = vec![0x00u8; TS_PACKET_SIZE];
        pes[0] = TS_SYNC_BYTE;
        pes[1] = 0x41; // PUSI=1, PID=0x0101
        pes[2] = 0x01;
        pes[3] = 0x10;
        pes[4..13].copy_from_slice(&[0x00, 0x00, 0x01, 0xE0, 0x00, 0x00, 0x80, 0x80, 0x05]);
        // Encode PTS = 90000 (1.0s at 90kHz)
        let pts = 90_000u64;
        pes[13] = 0x21 | (((pts >> 30) as u8 & 0x07) << 1);
        pes[14] = (pts >> 22) as u8;
        pes[15] = 0x01 | (((pts >> 15) as u8 & 0x7F) << 1);
        pes[16] = (pts >> 7) as u8;
        pes[17] = 0x01 | (((pts as u8) & 0x7F) << 1);
        stream.extend_from_slice(&pes);

        let report = inspect_mpeg_ts(&stream);
        assert_eq!(report.total_ts_packets, 3);
        assert_eq!(report.pmt_pid, Some(0x0100));
        assert_eq!(report.streams.len(), 2);
        assert_eq!(report.streams[0].stream_type, ElementaryStreamType::H264);
        assert_eq!(report.streams[0].pes_packets, 1);
        assert_eq!(report.streams[0].first_pts_90khz, Some(90_000));
        assert_eq!(report.streams[1].stream_type, ElementaryStreamType::AacAdts);
    }
}
