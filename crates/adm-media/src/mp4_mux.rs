//! Pure-Rust ISO-BMFF (fMP4 / DASH MP4) lossless track muxer — zero FFmpeg required.
//!
//! Mirrors the core idea of IDM's lightweight `idmvconv.dll`: when DASH or fMP4-HLS delivers
//! separate video (`init_v.mp4` + `seg_v*.m4s`) and audio (`init_a.mp4` + `seg_a*.m4s`) tracks,
//! we perform container-level ISO-BMFF box surgery to merge both tracks into a single valid MP4:
//!
//! 1. Keep `ftyp` from video init.
//! 2. Parse both `moov` boxes:
//!    - Copy `mvhd` and set `next_track_ID = 3`.
//!    - Copy video `trak` with `tkhd.track_ID = 1`, and audio `trak` with `tkhd.track_ID = 2`.
//!    - Merge `mvex` (`trex` boxes) with `track_ID = 1` (video) and `track_ID = 2` (audio).
//! 3. Interleave `(moof, mdat)` fragments from both streams, rewriting each fragment's
//!    `moof -> traf -> tfhd.track_ID` to `1` (video) or `2` (audio) and maintaining monotonic
//!    `mfhd.sequence_number`.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Mp4MuxError {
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
            // FullBox: 4 bytes (version + flags)
            // v0: creation(4) + mod(4) + track_ID(4) => offset 12
            // v1: creation(8) + mod(8) + track_ID(4) => offset 20
            let id_off = if version == 1 { 20 } else { 12 };
            if child.payload.len() < id_off + 4 {
                return Err(Mp4MuxError::Malformed("tkhd truncated before track_ID".into()));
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
    // `next_track_ID` is always the final 4 bytes of `mvhd` in both v0 and v1.
    payload[len - 4..len].copy_from_slice(&next_id.to_be_bytes());
    Ok(Mp4Box::new(*b"mvhd", payload))
}

/// Extract or synthesize a `trex` box for `track_id` from a `moov` box's `mvex`.
fn extract_or_default_trex(moov_children: &[Mp4Box], new_track_id: u32) -> Result<Mp4Box, Mp4MuxError> {
    if let Some(mvex) = moov_children.iter().find(|b| &b.box_type == b"mvex") {
        let mvex_children = parse_boxes(&mvex.payload)?;
        if let Some(trex) = mvex_children.iter().find(|b| &b.box_type == b"trex") {
            let mut payload = trex.payload.clone();
            if payload.len() >= 8 {
                // FullBox header (4) + track_ID (4)
                payload[4..8].copy_from_slice(&new_track_id.to_be_bytes());
                return Ok(Mp4Box::new(*b"trex", payload));
            }
        }
    }
    // Synthesize a standard default `trex` (FullBox v0 + track_ID + default_sample_description_index=1 + zeros)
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

/// Extract ordered `(moof, mdat)` fragment pairs from a sequence of boxes.
fn extract_fragments(boxes: &[Mp4Box]) -> Vec<(Mp4Box, Mp4Box)> {
    let mut frags = Vec::new();
    let mut pending_moof: Option<Mp4Box> = None;
    for b in boxes {
        if &b.box_type == b"moof" {
            pending_moof = Some(b.clone());
        } else if &b.box_type == b"mdat" {
            if let Some(moof) = pending_moof.take() {
                frags.push((moof, b.clone()));
            }
        }
    }
    frags
}

/// Losslessly mux a fragmented MP4 (fMP4 / DASH) video stream and audio stream into one MP4.
///
/// Both inputs may be concatenated `init.mp4 + seg1.m4s + seg2.m4s...` byte slices.
pub fn mux_fmp4_tracks(video_fmp4: &[u8], audio_fmp4: &[u8]) -> Result<Vec<u8>, Mp4MuxError> {
    let v_boxes = parse_boxes(video_fmp4)?;
    let a_boxes = parse_boxes(audio_fmp4)?;

    let ftyp = v_boxes
        .iter()
        .find(|b| &b.box_type == b"ftyp")
        .cloned()
        .unwrap_or_else(|| {
            // Synthesize ISO5/DASH-compatible ftyp
            let mut p = Vec::new();
            p.extend_from_slice(b"iso5");
            p.extend_from_slice(&512u32.to_be_bytes());
            p.extend_from_slice(b"iso5iso6mp41");
            Mp4Box::new(*b"ftyp", p)
        });

    let v_moov = v_boxes
        .iter()
        .find(|b| &b.box_type == b"moov")
        .ok_or(Mp4MuxError::MissingBox("video moov"))?;
    let a_moov = a_boxes
        .iter()
        .find(|b| &b.box_type == b"moov")
        .ok_or(Mp4MuxError::MissingBox("audio moov"))?;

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

    let v_frags = extract_fragments(&v_boxes);
    let a_frags = extract_fragments(&a_boxes);

    let mut out = Vec::with_capacity(video_fmp4.len() + audio_fmp4.len());
    out.extend_from_slice(&ftyp.serialize());
    out.extend_from_slice(&combined_moov.serialize());

    // Interleave video & audio fragments with monotonic mfhd.sequence_number
    let max_len = v_frags.len().max(a_frags.len());
    let mut seq = 1u32;
    for i in 0..max_len {
        if let Some((moof, mdat)) = v_frags.get(i) {
            out.extend_from_slice(&rewrite_moof(moof, 1, seq)?.serialize());
            out.extend_from_slice(&mdat.serialize());
            seq += 1;
        }
        if let Some((moof, mdat)) = a_frags.get(i) {
            out.extend_from_slice(&rewrite_moof(moof, 2, seq)?.serialize());
            out.extend_from_slice(&mdat.serialize());
            seq += 1;
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_synthetic_fmp4(track_id: u32, payload_byte: u8) -> Vec<u8> {
        let ftyp = Mp4Box::new(*b"ftyp", b"iso5\x00\x00\x00\x01iso5mp41".to_vec());
        // Minimal v0 mvhd (100 bytes payload; last 4 bytes = next_track_ID)
        let mut mvhd_p = vec![0u8; 100];
        mvhd_p[96..100].copy_from_slice(&(track_id + 1).to_be_bytes());
        let mvhd = Mp4Box::new(*b"mvhd", mvhd_p);

        // Minimal v0 tkhd (84 bytes payload; track_ID at offset 12..16)
        let mut tkhd_p = vec![0u8; 84];
        tkhd_p[12..16].copy_from_slice(&track_id.to_be_bytes());
        let tkhd = Mp4Box::new(*b"tkhd", tkhd_p);
        let trak = Mp4Box::new(*b"trak", tkhd.serialize());

        let mut trex_p = vec![0u8; 24];
        trex_p[4..8].copy_from_slice(&track_id.to_be_bytes());
        trex_p[8..12].copy_from_slice(&1u32.to_be_bytes());
        let mvex = Mp4Box::new(*b"mvex", Mp4Box::new(*b"trex", trex_p).serialize());

        let moov = Mp4Box::new(*b"moov", serialize_children(&[mvhd, trak, mvex]));

        // One fragment (moof + mdat)
        let mut mfhd_p = vec![0u8; 8];
        mfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        let mut tfhd_p = vec![0u8; 8];
        tfhd_p[4..8].copy_from_slice(&track_id.to_be_bytes());
        let traf = Mp4Box::new(*b"traf", Mp4Box::new(*b"tfhd", tfhd_p).serialize());
        let moof = Mp4Box::new(*b"moof", serialize_children(&[Mp4Box::new(*b"mfhd", mfhd_p), traf]));
        let mdat = Mp4Box::new(*b"mdat", vec![payload_byte; 64]);

        serialize_children(&[ftyp, moov, moof, mdat])
    }

    #[test]
    fn lossless_fmp4_mux_merges_tracks_and_rewrites_track_ids() {
        let video = make_synthetic_fmp4(1, 0xAA);
        let audio = make_synthetic_fmp4(1, 0xBB); // Note: both inputs use track_ID=1!

        let muxed = mux_fmp4_tracks(&video, &audio).unwrap();
        let top = parse_boxes(&muxed).unwrap();

        // Expected layout: ftyp, moov, moof(v), mdat(v), moof(a), mdat(a)
        let types: Vec<&[u8; 4]> = top.iter().map(|b| &b.box_type).collect();
        assert_eq!(types, vec![b"ftyp", b"moov", b"moof", b"mdat", b"moof", b"mdat"]);

        // Verify moov contains 2 traks (IDs 1 and 2) and mvex contains 2 trex boxes
        let moov_children = parse_boxes(&top[1].payload).unwrap();
        let traks: Vec<&Mp4Box> = moov_children.iter().filter(|b| &b.box_type == b"trak").collect();
        assert_eq!(traks.len(), 2);

        let tkhd1 = parse_boxes(&traks[0].payload).unwrap();
        let tkhd2 = parse_boxes(&traks[1].payload).unwrap();
        assert_eq!(u32::from_be_bytes(tkhd1[0].payload[12..16].try_into().unwrap()), 1);
        assert_eq!(u32::from_be_bytes(tkhd2[0].payload[12..16].try_into().unwrap()), 2);

        // Verify fragment 1 has track_ID=1, seq=1 and fragment 2 has track_ID=2, seq=2
        let moof1 = parse_boxes(&top[2].payload).unwrap();
        let moof2 = parse_boxes(&top[4].payload).unwrap();
        assert_eq!(u32::from_be_bytes(moof1[0].payload[4..8].try_into().unwrap()), 1);
        assert_eq!(u32::from_be_bytes(moof2[0].payload[4..8].try_into().unwrap()), 2);
        let tfhd2 = parse_boxes(&moof2[1].payload).unwrap();
        assert_eq!(u32::from_be_bytes(tfhd2[0].payload[4..8].try_into().unwrap()), 2);

        // Verify payloads untouched (100% lossless)
        assert_eq!(top[3].payload, vec![0xAA; 64]);
        assert_eq!(top[5].payload, vec![0xBB; 64]);
    }
}
