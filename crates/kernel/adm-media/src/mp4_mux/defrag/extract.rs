//! Sample extraction from fragmented ISO-BMFF (`moof` / `traf` / `tfhd` / `tfdt` / `trun`)
//! with inter-fragment `tfdt` gap compensation so VFR streams never drift.

use std::io::{Read, Seek};

use crate::mp4_mux::{
    BoxSpan, Mp4Box, Mp4MuxError, parse_boxes, read_box_from_span, trak_id, trak_timescale,
};

#[derive(Clone, Copy, Default)]
pub(super) struct TrexDefaults {
    pub(super) desc_idx: u32,
    pub(super) duration: u32,
    pub(super) size: u32,
    pub(super) flags: u32,
}

#[derive(Clone, Copy)]
pub(super) struct SampleRec {
    pub(super) file_offset: u64,
    pub(super) size: u32,
    pub(super) duration: u32,
    pub(super) cto: i32,
    pub(super) is_sync: bool,
}

#[derive(Clone, Copy)]
pub(super) struct EditEntry {
    pub(super) seg_dur: u64,
    pub(super) media_time: i64,
    pub(super) rate_int: i16,
    pub(super) rate_frac: i16,
}

pub(super) struct ExtractedTrack {
    pub(super) samples: Vec<SampleRec>,
    pub(super) first_tfdt: u64,
    pub(super) total_media_dur: u64,
    pub(super) has_non_sync: bool,
    pub(super) timescale: u32,
    pub(super) orig_edits: Vec<EditEntry>,
    pub(super) stsd: Mp4Box,
    pub(super) codec_brand: Option<[u8; 4]>,
}

fn parse_trex_defaults(moov_children: &[Mp4Box], orig_tid: Option<u32>) -> TrexDefaults {
    let Some(mvex) = moov_children.iter().find(|b| &b.box_type == b"mvex") else {
        return TrexDefaults::default();
    };
    let Ok(kids) = parse_boxes(&mvex.payload) else {
        return TrexDefaults::default();
    };
    let picked = orig_tid
        .and_then(|tid| {
            kids.iter().find(|b| {
                &b.box_type == b"trex"
                    && b.payload.len() >= 24
                    && u32::from_be_bytes(b.payload[4..8].try_into().unwrap()) == tid
            })
        })
        .or_else(|| {
            kids.iter()
                .find(|b| &b.box_type == b"trex" && b.payload.len() >= 24)
        });
    let Some(t) = picked else {
        return TrexDefaults::default();
    };
    TrexDefaults {
        desc_idx: u32::from_be_bytes(t.payload[8..12].try_into().unwrap()),
        duration: u32::from_be_bytes(t.payload[12..16].try_into().unwrap()),
        size: u32::from_be_bytes(t.payload[16..20].try_into().unwrap()),
        flags: u32::from_be_bytes(t.payload[20..24].try_into().unwrap()),
    }
}

fn extract_stsd_and_brand(trak: &Mp4Box) -> Option<(Mp4Box, Option<[u8; 4]>)> {
    let mdia = parse_boxes(&trak.payload)
        .ok()?
        .into_iter()
        .find(|b| &b.box_type == b"mdia")?;
    let minf = parse_boxes(&mdia.payload)
        .ok()?
        .into_iter()
        .find(|b| &b.box_type == b"minf")?;
    let stbl = parse_boxes(&minf.payload)
        .ok()?
        .into_iter()
        .find(|b| &b.box_type == b"stbl")?;
    let stsd = parse_boxes(&stbl.payload)
        .ok()?
        .into_iter()
        .find(|b| &b.box_type == b"stsd")?;
    if stsd.payload.len() < 16 {
        return None;
    }
    let count = u32::from_be_bytes(stsd.payload[4..8].try_into().ok()?);
    if count != 1 {
        return None;
    }
    let entry_type: [u8; 4] = stsd.payload[12..16].try_into().ok()?;
    if &entry_type == b"encv" || &entry_type == b"enca" {
        return None;
    }
    let brand = match &entry_type {
        b"avc1" | b"avc3" => Some(*b"avc1"),
        b"hvc1" | b"hev1" => Some(*b"hvc1"),
        b"av01" => Some(*b"av01"),
        _ => None,
    };
    Some((stsd, brand))
}

pub(super) fn parse_trak_edits(trak: &Mp4Box) -> Vec<EditEntry> {
    let Ok(kids) = parse_boxes(&trak.payload) else {
        return Vec::new();
    };
    let Some(edts) = kids.iter().find(|b| &b.box_type == b"edts") else {
        return Vec::new();
    };
    let Ok(edts_kids) = parse_boxes(&edts.payload) else {
        return Vec::new();
    };
    let Some(elst) = edts_kids.iter().find(|b| &b.box_type == b"elst") else {
        return Vec::new();
    };
    if elst.payload.len() < 8 {
        return Vec::new();
    }
    let ver = elst.payload[0];
    let step = if ver == 1 { 20 } else { 12 };
    let max_entries = elst.payload.len().saturating_sub(8) / step;
    let count = (u32::from_be_bytes(elst.payload[4..8].try_into().unwrap()) as usize)
        .min(max_entries);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = 8 + i * step;
        if off + step > elst.payload.len() {
            break;
        }
        let (seg_dur, media_time, rate_off) = if ver == 1 {
            (
                u64::from_be_bytes(elst.payload[off..off + 8].try_into().unwrap()),
                i64::from_be_bytes(elst.payload[off + 8..off + 16].try_into().unwrap()),
                off + 16,
            )
        } else {
            (
                u32::from_be_bytes(elst.payload[off..off + 4].try_into().unwrap()) as u64,
                i32::from_be_bytes(elst.payload[off + 4..off + 8].try_into().unwrap()) as i64,
                off + 8,
            )
        };
        let rate_int = i16::from_be_bytes(elst.payload[rate_off..rate_off + 2].try_into().unwrap());
        let rate_frac =
            i16::from_be_bytes(elst.payload[rate_off + 2..rate_off + 4].try_into().unwrap());
        out.push(EditEntry {
            seg_dur,
            media_time,
            rate_int,
            rate_frac,
        });
    }
    out
}

fn read_tfdt_value(tfdt: &Mp4Box) -> Option<u64> {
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

struct ParsedTfhd {
    track_id: u32,
    base_data_offset: u64,
    has_explicit_base: bool,
    def_dur: u32,
    def_size: u32,
    def_flags: u32,
}

fn parse_tfhd(
    tfhd: &Mp4Box,
    trex: TrexDefaults,
    moof_offset: u64,
    implicit_cursor: u64,
    traf_idx: usize,
) -> Option<ParsedTfhd> {
    if tfhd.payload.len() < 8 {
        return None;
    }
    let flags = u32::from_be_bytes([0, tfhd.payload[1], tfhd.payload[2], tfhd.payload[3]]);
    let track_id = u32::from_be_bytes(tfhd.payload[4..8].try_into().unwrap());
    let mut pos = 8usize;
    let mut base_data_offset = if (flags & 0x020000) != 0 || traf_idx == 0 {
        moof_offset
    } else {
        implicit_cursor
    };
    let has_explicit_base = (flags & 0x000001) != 0;
    if has_explicit_base {
        base_data_offset = u64::from_be_bytes(tfhd.payload.get(pos..pos + 8)?.try_into().ok()?);
        pos += 8;
    }
    if (flags & 0x000002) != 0 {
        let idx = u32::from_be_bytes(tfhd.payload.get(pos..pos + 4)?.try_into().ok()?);
        if idx != 0 && idx != 1 && trex.desc_idx != 0 && idx != trex.desc_idx {
            return None;
        }
        pos += 4;
    }
    let mut def_dur = trex.duration;
    if (flags & 0x000008) != 0 {
        def_dur = u32::from_be_bytes(tfhd.payload.get(pos..pos + 4)?.try_into().ok()?);
        pos += 4;
    }
    let mut def_size = trex.size;
    if (flags & 0x000010) != 0 {
        def_size = u32::from_be_bytes(tfhd.payload.get(pos..pos + 4)?.try_into().ok()?);
        pos += 4;
    }
    let mut def_flags = trex.flags;
    if (flags & 0x000020) != 0 {
        def_flags = u32::from_be_bytes(tfhd.payload.get(pos..pos + 4)?.try_into().ok()?);
    }
    Some(ParsedTfhd {
        track_id,
        base_data_offset,
        has_explicit_base,
        def_dur,
        def_size,
        def_flags,
    })
}

fn append_trun_samples(
    trun: &Mp4Box,
    tfhd: &ParsedTfhd,
    file_len: u64,
    run_cursor: &mut u64,
    cur_dts: &mut i64,
    has_non_sync: &mut bool,
    samples: &mut Vec<SampleRec>,
) -> Option<()> {
    if trun.payload.len() < 8 {
        return None;
    }
    let ver = trun.payload[0];
    let flags = u32::from_be_bytes([0, trun.payload[1], trun.payload[2], trun.payload[3]]);
    let count = u32::from_be_bytes(trun.payload[4..8].try_into().unwrap()) as usize;
    let mut rpos = 8usize;

    if (flags & 0x000001) != 0 {
        let data_off = i32::from_be_bytes(trun.payload.get(rpos..rpos + 4)?.try_into().ok()?);
        rpos += 4;
        let abs = tfhd.base_data_offset as i128 + data_off as i128;
        if abs < 0 || abs as u64 > file_len {
            return None;
        }
        *run_cursor = abs as u64;
    }
    let first_flags = if (flags & 0x000004) != 0 {
        let f = u32::from_be_bytes(trun.payload.get(rpos..rpos + 4)?.try_into().ok()?);
        rpos += 4;
        Some(f)
    } else {
        None
    };

    for i in 0..count {
        let dur = if (flags & 0x000100) != 0 {
            let v = u32::from_be_bytes(trun.payload.get(rpos..rpos + 4)?.try_into().ok()?);
            rpos += 4;
            v
        } else {
            tfhd.def_dur
        };
        let size = if (flags & 0x000200) != 0 {
            let v = u32::from_be_bytes(trun.payload.get(rpos..rpos + 4)?.try_into().ok()?);
            rpos += 4;
            v
        } else {
            tfhd.def_size
        };
        let sflags = if (flags & 0x000400) != 0 {
            let v = u32::from_be_bytes(trun.payload.get(rpos..rpos + 4)?.try_into().ok()?);
            rpos += 4;
            v
        } else if i == 0 {
            first_flags.unwrap_or(tfhd.def_flags)
        } else {
            tfhd.def_flags
        };
        let cto = if (flags & 0x000800) != 0 {
            let raw = trun.payload.get(rpos..rpos + 4)?;
            rpos += 4;
            if ver == 0 {
                let u = u32::from_be_bytes(raw.try_into().ok()?);
                if u > i32::MAX as u32 {
                    return None;
                }
                u as i32
            } else {
                i32::from_be_bytes(raw.try_into().ok()?)
            }
        } else {
            0
        };

        if size == 0 || dur == 0 {
            return None;
        }
        let end_off = (*run_cursor).checked_add(size as u64)?;
        if end_off > file_len {
            return None;
        }
        let is_sync = (sflags & 0x0001_0000) == 0;
        if !is_sync {
            *has_non_sync = true;
        }
        samples.push(SampleRec {
            file_offset: *run_cursor,
            size,
            duration: dur,
            cto,
            is_sync,
        });
        *run_cursor = end_off;
        *cur_dts = cur_dts.saturating_add(dur as i64);
    }
    Some(())
}

pub(super) fn extract_track_samples<R: Read + Seek>(
    reader: &mut R,
    spans: &[BoxSpan],
    file_len: u64,
    trak: &Mp4Box,
    moov_children: &[Mp4Box],
) -> Result<Option<ExtractedTrack>, Mp4MuxError> {
    let Some((stsd, codec_brand)) = extract_stsd_and_brand(trak) else {
        return Ok(None);
    };
    let timescale = trak_timescale(trak).unwrap_or(0);
    if timescale == 0 {
        return Ok(None);
    }
    let orig_tid = trak_id(trak);
    let trex = parse_trex_defaults(moov_children, orig_tid);
    let orig_edits = parse_trak_edits(trak);

    let mut samples: Vec<SampleRec> = Vec::new();
    let mut first_tfdt: Option<u64> = None;
    let mut cur_dts: i64 = 0;
    let mut has_non_sync = false;
    let mut pending_moof: Option<BoxSpan> = None;

    for &span in spans {
        if &span.box_type == b"moof" {
            pending_moof = Some(span);
            continue;
        }
        if &span.box_type != b"mdat" {
            continue;
        }
        let Some(moof_span) = pending_moof.take() else {
            continue;
        };
        let moof = read_box_from_span(reader, moof_span)?;
        let moof_kids = parse_boxes(&moof.payload)?;
        let mdat_payload_off = span.box_offset + span.header_len;

        let mut traf_idx = 0usize;
        let mut implicit_cursor = mdat_payload_off;
        for traf in moof_kids.iter().filter(|b| &b.box_type == b"traf") {
            let traf_kids = parse_boxes(&traf.payload)?;
            let Some(tfhd_box) = traf_kids.iter().find(|b| &b.box_type == b"tfhd") else {
                return Ok(None);
            };
            let Some(tfhd) = parse_tfhd(
                tfhd_box,
                trex,
                moof_span.box_offset,
                implicit_cursor,
                traf_idx,
            ) else {
                return Ok(None);
            };
            if let Some(expected_tid) = orig_tid
                && tfhd.track_id != expected_tid
            {
                continue;
            }

            if let Some(tfdt_val) = traf_kids
                .iter()
                .find(|b| &b.box_type == b"tfdt")
                .and_then(read_tfdt_value)
            {
                let base = *first_tfdt.get_or_insert(tfdt_val);
                if let Ok(expected_rel) = i64::try_from(tfdt_val as i128 - base as i128)
                    && !samples.is_empty()
                    && expected_rel != cur_dts
                    && let Some(gap) = expected_rel.checked_sub(cur_dts)
                {
                    let last = samples.last_mut().unwrap();
                    if let Some(adjusted) = (last.duration as i64).checked_add(gap)
                        && adjusted >= 1
                        && adjusted <= u32::MAX as i64
                    {
                        last.duration = adjusted as u32;
                        cur_dts = expected_rel;
                    }
                }
            }

            let truns: Vec<&Mp4Box> = traf_kids
                .iter()
                .filter(|b| &b.box_type == b"trun")
                .collect();
            if truns.is_empty() {
                return Ok(None);
            }
            let mut run_cursor =
                if tfhd.has_explicit_base && tfhd.base_data_offset >= mdat_payload_off {
                    tfhd.base_data_offset
                } else {
                    mdat_payload_off
                };
            for trun in truns {
                if append_trun_samples(
                    trun,
                    &tfhd,
                    file_len,
                    &mut run_cursor,
                    &mut cur_dts,
                    &mut has_non_sync,
                    &mut samples,
                )
                .is_none()
                {
                    return Ok(None);
                }
            }
            implicit_cursor = run_cursor;
            traf_idx += 1;
        }
    }

    if samples.is_empty() {
        return Ok(None);
    }
    let total_media_dur: u64 = samples.iter().map(|s| s.duration as u64).sum();
    Ok(Some(ExtractedTrack {
        samples,
        first_tfdt: first_tfdt.unwrap_or(0),
        total_media_dur,
        has_non_sync,
        timescale,
        orig_edits,
        stsd,
        codec_brand,
    }))
}
