//! Pure-Rust streaming MPEG-TS -> MP4 (ISO-BMFF) lossless remuxer — zero FFmpeg required.
//!
//! `convert_ts_file_to_mp4` streams TS packets in 64 KiB buffered chunks, writes AVCC video and
//! raw AAC audio samples directly to temporary sample files while keeping only compact sample
//! tables (`stsz`/`stts`/`ctts`/`stss`/`co64`) in memory, and emits a faststart MP4 (`ftyp` +
//! `moov` + streamed `mdat`) with constant O(1) payload RAM.

mod adts;
mod h264;
mod mp4_writer;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

use crate::ts_demux::{find_ts_sync, ElementaryStreamType, TS_PACKET_SIZE, TS_SYNC_BYTE};
use adts::{PreparedAudioMeta, StreamingAdtsWriter};
use h264::{PreparedVideoMeta, StreamingH264Writer};

const TS_IO_BUF: usize = TS_PACKET_SIZE * 348; // ~64 KiB, exact multiple of 188 bytes
static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum TsToMp4Error {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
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

struct TempFileGuard {
    path: PathBuf,
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Convert an MPEG-TS byte slice (H.264 and/or ADTS AAC) into a lossless faststart MP4 buffer.
pub fn convert_ts_to_mp4(ts_data: &[u8]) -> Result<Vec<u8>, TsToMp4Error> {
    let mut reader = Cursor::new(ts_data);
    let mut video_buf = Vec::new();
    let mut audio_buf = Vec::new();
    let (video_meta, audio_meta) = stream_demux_ts(&mut reader, &mut video_buf, &mut audio_buf)?;

    let mut v_cur = Cursor::new(video_buf);
    let mut a_cur = Cursor::new(audio_buf);
    let mut out = Vec::new();
    mp4_writer::write_mp4_streaming(
        video_meta.as_ref().map(|m| (m, &mut v_cur)),
        audio_meta.as_ref().map(|m| (m, &mut a_cur)),
        &mut out,
    )?;
    Ok(out)
}

/// Stream-convert an MPEG-TS file on disk into a faststart MP4 at `out_path` using O(1) payload RAM.
/// Returns the final MP4 file size in bytes.
pub fn convert_ts_file_to_mp4(in_path: &Path, out_path: &Path) -> Result<u64, TsToMp4Error> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let work_dir = out_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    let nonce = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let v_tmp = TempFileGuard {
        path: work_dir.join(format!(".adm_ts2mp4_v_{pid}_{nonce}.tmp")),
    };
    let a_tmp = TempFileGuard {
        path: work_dir.join(format!(".adm_ts2mp4_a_{pid}_{nonce}.tmp")),
    };

    let v_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&v_tmp.path)?;
    let a_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&a_tmp.path)?;

    let mut reader = BufReader::with_capacity(TS_IO_BUF, File::open(in_path)?);
    let mut v_writer = BufWriter::with_capacity(64 * 1024, v_file);
    let mut a_writer = BufWriter::with_capacity(64 * 1024, a_file);

    let (video_meta, audio_meta) = stream_demux_ts(&mut reader, &mut v_writer, &mut a_writer)?;
    let mut v_file = v_writer.into_inner().map_err(|e| e.into_error())?;
    let mut a_file = a_writer.into_inner().map_err(|e| e.into_error())?;
    v_file.seek(SeekFrom::Start(0))?;
    a_file.seek(SeekFrom::Start(0))?;

    let mut v_reader = BufReader::with_capacity(64 * 1024, v_file);
    let mut a_reader = BufReader::with_capacity(64 * 1024, a_file);
    let mut out_writer = BufWriter::with_capacity(64 * 1024, File::create(out_path)?);

    match mp4_writer::write_mp4_streaming(
        video_meta.as_ref().map(|m| (m, &mut v_reader)),
        audio_meta.as_ref().map(|m| (m, &mut a_reader)),
        &mut out_writer,
    ) {
        Ok(total) => {
            out_writer.flush()?;
            Ok(total)
        }
        Err(e) => {
            drop(out_writer);
            let _ = std::fs::remove_file(out_path);
            Err(e.into())
        }
    }
}

fn stream_demux_ts<R: Read, WV: Write, WA: Write>(
    reader: &mut R,
    video_sink: &mut WV,
    audio_sink: &mut WA,
) -> Result<(Option<PreparedVideoMeta>, Option<PreparedAudioMeta>), TsToMp4Error> {
    // Read initial probe window to align onto the first 0x47 sync byte.
    let mut probe = vec![0u8; TS_PACKET_SIZE * 2];
    let probe_len = read_up_to(reader, &mut probe)?;
    probe.truncate(probe_len);
    let start = find_ts_sync(&probe)
        .ok_or_else(|| TsToMp4Error::InvalidTs("no 0x47 sync byte found".into()))?;

    let mut pmt_pid: Option<u16> = None;
    let mut video_pid: Option<u16> = None;
    let mut audio_pid: Option<u16> = None;
    let mut pending_video: Option<Vec<u8>> = None;
    let mut pending_audio: Option<Vec<u8>> = None;

    let mut h264_writer = StreamingH264Writer::new();
    let mut adts_writer = StreamingAdtsWriter::new();

    let mut carry = probe[start..].to_vec();
    let mut chunk = vec![0u8; TS_IO_BUF];

    loop {
        let mut offset = 0usize;
        while offset + TS_PACKET_SIZE <= carry.len() {
            let pkt = &carry[offset..offset + TS_PACKET_SIZE];
            offset += TS_PACKET_SIZE;
            if pkt[0] != TS_SYNC_BYTE {
                continue;
            }
            process_ts_packet(
                pkt,
                &mut pmt_pid,
                &mut video_pid,
                &mut audio_pid,
                &mut pending_video,
                &mut pending_audio,
                &mut h264_writer,
                &mut adts_writer,
                video_sink,
                audio_sink,
            )?;
        }
        if offset > 0 {
            carry.drain(..offset);
        }

        let n = reader.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        carry.extend_from_slice(&chunk[..n]);
    }

    if let Some(raw) = pending_video.take() {
        if let Some(unit) = parse_pes_unit(&raw) {
            h264_writer.push_pes(&unit, video_sink)?;
        }
    }
    if let Some(raw) = pending_audio.take() {
        if let Some(unit) = parse_pes_unit(&raw) {
            adts_writer.push_pes_payload(&unit.payload, audio_sink)?;
        }
    }

    let video_meta = if h264_writer.has_samples() {
        Some(h264_writer.finish()?)
    } else {
        None
    };
    let audio_meta = adts_writer.finish();

    if video_meta.is_none() && audio_meta.is_none() {
        return Err(TsToMp4Error::NoSupportedTracks);
    }
    Ok((video_meta, audio_meta))
}

#[allow(clippy::too_many_arguments)]
fn process_ts_packet<WV: Write, WA: Write>(
    pkt: &[u8],
    pmt_pid: &mut Option<u16>,
    video_pid: &mut Option<u16>,
    audio_pid: &mut Option<u16>,
    pending_video: &mut Option<Vec<u8>>,
    pending_audio: &mut Option<Vec<u8>>,
    h264_writer: &mut StreamingH264Writer,
    adts_writer: &mut StreamingAdtsWriter,
    video_sink: &mut WV,
    audio_sink: &mut WA,
) -> io::Result<()> {
    let pusi = (pkt[1] & 0x40) != 0;
    let pid = (((pkt[1] & 0x1F) as u16) << 8) | (pkt[2] as u16);
    let afc = (pkt[3] >> 4) & 0x03;
    if (afc & 0x01) == 0 {
        return Ok(());
    }
    let mut off = 4usize;
    if (afc & 0x02) != 0 {
        off += 1 + pkt[4] as usize;
    }
    if off >= TS_PACKET_SIZE {
        return Ok(());
    }
    let payload = &pkt[off..];

    if pid == 0x0000 && pusi {
        if let Some(p) = parse_pat_pid(payload) {
            *pmt_pid = Some(p);
        }
        return Ok(());
    }

    if Some(pid) == *pmt_pid && pusi {
        for (es_pid, st) in parse_pmt_entries(payload) {
            match st {
                ElementaryStreamType::H264 if video_pid.is_none() => *video_pid = Some(es_pid),
                ElementaryStreamType::AacAdts if audio_pid.is_none() => *audio_pid = Some(es_pid),
                _ => {}
            }
        }
        return Ok(());
    }

    if Some(pid) == *video_pid {
        if pusi {
            if let Some(raw) = pending_video.take() {
                if let Some(unit) = parse_pes_unit(&raw) {
                    h264_writer.push_pes(&unit, video_sink)?;
                }
            }
            *pending_video = Some(payload.to_vec());
        } else if let Some(buf) = pending_video.as_mut() {
            buf.extend_from_slice(payload);
        }
    } else if Some(pid) == *audio_pid {
        if pusi {
            if let Some(raw) = pending_audio.take() {
                if let Some(unit) = parse_pes_unit(&raw) {
                    adts_writer.push_pes_payload(&unit.payload, audio_sink)?;
                }
            }
            *pending_audio = Some(payload.to_vec());
        } else if let Some(buf) = pending_audio.as_mut() {
            buf.extend_from_slice(payload);
        }
    }
    Ok(())
}

fn read_up_to<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = reader.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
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
