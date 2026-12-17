//! Standard MP4 sample-table (`stts`, `ctts`, `stss`, `stsc`, `stsz`, `stco`/`co64`)
//! and synchronized Edit List (`edts`/`elst`) builders.

use crate::mp4_mux::{Mp4Box, Mp4MuxError, parse_boxes, scale_duration, serialize_children};

use super::extract::{EditEntry, ExtractedTrack, SampleRec};

pub(super) fn normalize_track_pts_and_edits(
    track: &mut ExtractedTrack,
    orig_movie_ts: u32,
    out_movie_ts: u32,
    extra_delay_movie_ticks: u64,
) -> (Option<Mp4Box>, u64) {
    let mut dts = 0i64;
    let mut min_pts = i64::MAX;
    for s in track.samples.iter().take(32) {
        min_pts = min_pts.min(dts + s.cto as i64);
        dts += s.duration as i64;
    }
    if min_pts == i64::MAX {
        min_pts = 0;
    }

    let mut pts_shift = 0i64;
    if min_pts < 0 {
        let delta = -min_pts;
        if let Ok(delta_i32) = i32::try_from(delta)
            && track
                .samples
                .iter()
                .all(|s| s.cto.checked_add(delta_i32).is_some())
        {
            for s in &mut track.samples {
                s.cto += delta_i32;
            }
            pts_shift = delta;
            min_pts = 0;
        }
    }

    let full_movie_dur = scale_duration(track.total_media_dur, track.timescale, out_movie_ts);
    let mut entries: Vec<EditEntry> = Vec::new();
    if extra_delay_movie_ticks > 0 {
        entries.push(EditEntry {
            seg_dur: extra_delay_movie_ticks,
            media_time: -1,
            rate_int: 1,
            rate_frac: 0,
        });
    }

    if !track.orig_edits.is_empty() {
        for e in &track.orig_edits {
            let mut media_time = e.media_time;
            if media_time >= 0 {
                if let Ok(first_tfdt_i64) = i64::try_from(track.first_tfdt)
                    && first_tfdt_i64 > 0
                    && media_time >= first_tfdt_i64
                {
                    media_time -= first_tfdt_i64;
                }
                media_time = media_time.saturating_add(pts_shift);
            }
            let is_sentinel =
                e.seg_dur == 0 || e.seg_dur == u32::MAX as u64 || e.seg_dur == u64::MAX;
            let seg_dur = if is_sentinel {
                let trim_ticks = if media_time > 0 { media_time as u64 } else { 0 };
                let playable = track.total_media_dur.saturating_sub(trim_ticks);
                scale_duration(playable, track.timescale, out_movie_ts).max(1)
            } else {
                scale_duration(e.seg_dur, orig_movie_ts, out_movie_ts)
            };
            if seg_dur > 0 {
                entries.push(EditEntry {
                    seg_dur,
                    media_time,
                    rate_int: if e.rate_int == 0 { 1 } else { e.rate_int },
                    rate_frac: e.rate_frac,
                });
            }
        }
    } else if extra_delay_movie_ticks > 0 || min_pts > 0 || pts_shift > 0 {
        let start_media = min_pts.max(0).saturating_add(pts_shift);
        let playable = track.total_media_dur.saturating_sub(start_media as u64);
        let play_dur = scale_duration(playable, track.timescale, out_movie_ts).max(1);
        entries.push(EditEntry {
            seg_dur: play_dur,
            media_time: start_media,
            rate_int: 1,
            rate_frac: 0,
        });
    }

    if entries.is_empty() {
        return (None, full_movie_dur);
    }
    let total_tkhd_dur: u64 = entries
        .iter()
        .fold(0u64, |acc, e| acc.saturating_add(e.seg_dur));
    let use_v1 = entries.iter().any(|e| {
        e.seg_dur > u32::MAX as u64
            || e.media_time < i32::MIN as i64
            || e.media_time > i32::MAX as i64
    });
    let mut p = Vec::with_capacity(8 + entries.len() * if use_v1 { 20 } else { 12 });
    p.push(if use_v1 { 1 } else { 0 });
    p.extend_from_slice(&[0, 0, 0]);
    p.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    for e in entries {
        if use_v1 {
            p.extend_from_slice(&e.seg_dur.to_be_bytes());
            p.extend_from_slice(&e.media_time.to_be_bytes());
        } else {
            p.extend_from_slice(&(e.seg_dur as u32).to_be_bytes());
            p.extend_from_slice(&(e.media_time as i32).to_be_bytes());
        }
        p.extend_from_slice(&e.rate_int.to_be_bytes());
        p.extend_from_slice(&e.rate_frac.to_be_bytes());
    }
    let edts = Mp4Box::new(*b"edts", Mp4Box::new(*b"elst", p).serialize());
    (Some(edts), total_tkhd_dur.max(1))
}

fn build_stts(samples: &[SampleRec]) -> Mp4Box {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for s in samples {
        if let Some(last) = runs.last_mut()
            && last.1 == s.duration
        {
            last.0 += 1;
            continue;
        }
        runs.push((1, s.duration));
    }
    let mut p = Vec::with_capacity(8 + runs.len() * 8);
    p.extend_from_slice(&[0, 0, 0, 0]);
    p.extend_from_slice(&(runs.len() as u32).to_be_bytes());
    for (cnt, dur) in runs {
        p.extend_from_slice(&cnt.to_be_bytes());
        p.extend_from_slice(&dur.to_be_bytes());
    }
    Mp4Box::new(*b"stts", p)
}

fn build_ctts(samples: &[SampleRec]) -> Option<Mp4Box> {
    if !samples.iter().any(|s| s.cto != 0) {
        return None;
    }
    let has_negative = samples.iter().any(|s| s.cto < 0);
    let mut runs: Vec<(u32, i32)> = Vec::new();
    for s in samples {
        if let Some(last) = runs.last_mut()
            && last.1 == s.cto
        {
            last.0 += 1;
            continue;
        }
        runs.push((1, s.cto));
    }
    let mut p = Vec::with_capacity(8 + runs.len() * 8);
    p.push(if has_negative { 1 } else { 0 });
    p.extend_from_slice(&[0, 0, 0]);
    p.extend_from_slice(&(runs.len() as u32).to_be_bytes());
    for (cnt, off) in runs {
        p.extend_from_slice(&cnt.to_be_bytes());
        p.extend_from_slice(&off.to_be_bytes());
    }
    Some(Mp4Box::new(*b"ctts", p))
}

fn build_stss(samples: &[SampleRec]) -> Option<Mp4Box> {
    let syncs: Vec<u32> = samples
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s.is_sync.then_some((i + 1) as u32))
        .collect();
    if syncs.is_empty() || syncs.len() == samples.len() {
        return None;
    }
    let mut p = Vec::with_capacity(8 + syncs.len() * 4);
    p.extend_from_slice(&[0, 0, 0, 0]);
    p.extend_from_slice(&(syncs.len() as u32).to_be_bytes());
    for n in syncs {
        p.extend_from_slice(&n.to_be_bytes());
    }
    Some(Mp4Box::new(*b"stss", p))
}

fn build_stsc(chunk_sample_counts: &[u32]) -> Mp4Box {
    let mut entries: Vec<(u32, u32)> = Vec::new();
    let mut prev_cnt = 0u32;
    for (idx, &cnt) in chunk_sample_counts.iter().enumerate() {
        if cnt != prev_cnt {
            entries.push(((idx + 1) as u32, cnt));
            prev_cnt = cnt;
        }
    }
    let mut p = Vec::with_capacity(8 + entries.len() * 12);
    p.extend_from_slice(&[0, 0, 0, 0]);
    p.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    for (first_chunk, spc) in entries {
        p.extend_from_slice(&first_chunk.to_be_bytes());
        p.extend_from_slice(&spc.to_be_bytes());
        p.extend_from_slice(&1u32.to_be_bytes());
    }
    Mp4Box::new(*b"stsc", p)
}

fn build_stsz(samples: &[SampleRec]) -> Mp4Box {
    let mut p = Vec::with_capacity(12 + samples.len() * 4);
    p.extend_from_slice(&[0, 0, 0, 0]);
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&(samples.len() as u32).to_be_bytes());
    for s in samples {
        p.extend_from_slice(&s.size.to_be_bytes());
    }
    Mp4Box::new(*b"stsz", p)
}

fn build_chunk_offset_box(offsets: &[u64]) -> Mp4Box {
    let needs_64 = offsets.iter().any(|&o| o > u32::MAX as u64);
    if needs_64 {
        let mut p = Vec::with_capacity(8 + offsets.len() * 8);
        p.extend_from_slice(&[0, 0, 0, 0]);
        p.extend_from_slice(&(offsets.len() as u32).to_be_bytes());
        for &o in offsets {
            p.extend_from_slice(&o.to_be_bytes());
        }
        Mp4Box::new(*b"co64", p)
    } else {
        let mut p = Vec::with_capacity(8 + offsets.len() * 4);
        p.extend_from_slice(&[0, 0, 0, 0]);
        p.extend_from_slice(&(offsets.len() as u32).to_be_bytes());
        for &o in offsets {
            p.extend_from_slice(&(o as u32).to_be_bytes());
        }
        Mp4Box::new(*b"stco", p)
    }
}

pub(super) struct StandardTrakBuild<'a> {
    pub(super) orig_trak: &'a Mp4Box,
    pub(super) track_id: u32,
    pub(super) tkhd_dur: u64,
    pub(super) edts_box: Option<&'a Mp4Box>,
    pub(super) track: &'a ExtractedTrack,
    pub(super) is_video: bool,
    pub(super) chunk_counts: &'a [u32],
    pub(super) chunk_offsets: &'a [u64],
}

pub(super) fn rebuild_standard_trak(spec: &StandardTrakBuild<'_>) -> Result<Mp4Box, Mp4MuxError> {
    let mut kids = parse_boxes(&spec.orig_trak.payload)?;
    let mut out_kids = Vec::with_capacity(kids.len() + 1);
    for mut child in kids.drain(..) {
        if &child.box_type == b"edts" {
            continue;
        }
        if &child.box_type == b"tkhd" {
            if !child.payload.is_empty() {
                let ver = child.payload[0];
                if ver == 1 && child.payload.len() >= 36 {
                    child.payload[20..24].copy_from_slice(&spec.track_id.to_be_bytes());
                    child.payload[28..36].copy_from_slice(&spec.tkhd_dur.to_be_bytes());
                } else if ver == 0 && child.payload.len() >= 24 {
                    child.payload[12..16].copy_from_slice(&spec.track_id.to_be_bytes());
                    let clamped = spec.tkhd_dur.min(u32::MAX as u64) as u32;
                    child.payload[20..24].copy_from_slice(&clamped.to_be_bytes());
                }
            }
            out_kids.push(child);
            if let Some(edts) = spec.edts_box {
                out_kids.push(edts.clone());
            }
            continue;
        }
        if &child.box_type == b"mdia" {
            let mut mdia_kids = parse_boxes(&child.payload)?;
            for mc in &mut mdia_kids {
                if &mc.box_type == b"mdhd" && !mc.payload.is_empty() {
                    if mc.payload[0] == 1 && mc.payload.len() >= 32 {
                        mc.payload[24..32]
                            .copy_from_slice(&spec.track.total_media_dur.to_be_bytes());
                    } else if mc.payload[0] == 0 && mc.payload.len() >= 20 {
                        let clamped = spec.track.total_media_dur.min(u32::MAX as u64) as u32;
                        mc.payload[16..20].copy_from_slice(&clamped.to_be_bytes());
                    }
                } else if &mc.box_type == b"minf" {
                    let mut minf_kids = parse_boxes(&mc.payload)?;
                    for minfc in &mut minf_kids {
                        if &minfc.box_type == b"stbl" {
                            let mut stbl_kids =
                                vec![spec.track.stsd.clone(), build_stts(&spec.track.samples)];
                            if let Some(ctts) = build_ctts(&spec.track.samples) {
                                stbl_kids.push(ctts);
                            }
                            if spec.is_video
                                && spec.track.has_non_sync
                                && let Some(stss) = build_stss(&spec.track.samples)
                            {
                                stbl_kids.push(stss);
                            }
                            stbl_kids.push(build_stsc(spec.chunk_counts));
                            stbl_kids.push(build_stsz(&spec.track.samples));
                            stbl_kids.push(build_chunk_offset_box(spec.chunk_offsets));
                            minfc.payload = serialize_children(&stbl_kids);
                        }
                    }
                    mc.payload = serialize_children(&minf_kids);
                }
            }
            child.payload = serialize_children(&mdia_kids);
        }
        out_kids.push(child);
    }
    Ok(Mp4Box::new(*b"trak", serialize_children(&out_kids)))
}

pub(super) fn build_standard_ftyp(codec_brand: Option<[u8; 4]>) -> Mp4Box {
    let mut p = Vec::with_capacity(28);
    p.extend_from_slice(b"isom");
    p.extend_from_slice(&512u32.to_be_bytes());
    p.extend_from_slice(b"isomiso2");
    if let Some(b) = codec_brand {
        p.extend_from_slice(&b);
    }
    p.extend_from_slice(b"mp41");
    Mp4Box::new(*b"ftyp", p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mp4_mux::defrag::extract::{extract_track_samples, parse_trak_edits};
    use crate::mp4_mux::scan_top_level_boxes;
    use std::io::Cursor;

    #[test]
    fn elst_with_huge_entry_count_does_not_oom() {
        let mut elst_p = vec![0u8; 16];
        elst_p[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        let edts = Mp4Box::new(*b"edts", Mp4Box::new(*b"elst", elst_p).serialize());
        let trak = Mp4Box::new(*b"trak", edts.serialize());
        assert!(parse_trak_edits(&trak).is_empty());
    }

    #[test]
    fn rebuild_standard_trak_handles_empty_tkhd_payload() {
        let orig_trak = Mp4Box::new(*b"trak", Mp4Box::new(*b"tkhd", Vec::new()).serialize());
        let track = ExtractedTrack {
            samples: vec![SampleRec {
                file_offset: 0,
                size: 16,
                duration: 1000,
                cto: 0,
                is_sync: true,
            }],
            first_tfdt: 0,
            total_media_dur: 1000,
            has_non_sync: false,
            timescale: 1000,
            orig_edits: Vec::new(),
            stsd: Mp4Box::new(*b"stsd", vec![0u8; 16]),
            codec_brand: None,
        };
        let rebuilt = rebuild_standard_trak(&StandardTrakBuild {
            orig_trak: &orig_trak,
            track_id: 1,
            tkhd_dur: 1000,
            edts_box: None,
            track: &track,
            is_video: true,
            chunk_counts: &[1],
            chunk_offsets: &[0],
        })
        .unwrap();
        let kids = parse_boxes(&rebuilt.payload).unwrap();
        assert_eq!(&kids[0].box_type, b"tkhd");
        assert!(kids[0].payload.is_empty());
    }

    #[test]
    fn huge_tfdt_and_elst_durations_do_not_overflow() {
        let mut track = ExtractedTrack {
            samples: vec![SampleRec {
                file_offset: 0,
                size: 16,
                duration: 1000,
                cto: 0,
                is_sync: true,
            }],
            first_tfdt: u64::MAX,
            total_media_dur: 1000,
            has_non_sync: false,
            timescale: 1000,
            orig_edits: vec![
                EditEntry {
                    seg_dur: u64::MAX - 10,
                    media_time: 0,
                    rate_int: 1,
                    rate_frac: 0,
                },
                EditEntry {
                    seg_dur: u64::MAX - 10,
                    media_time: 0,
                    rate_int: 1,
                    rate_frac: 0,
                },
            ],
            stsd: Mp4Box::new(*b"stsd", vec![0u8; 16]),
            codec_brand: None,
        };
        let (edts, tkhd_dur) = normalize_track_pts_and_edits(&mut track, 1000, 1000, 0);
        assert!(edts.is_some());
        assert_eq!(tkhd_dur, u64::MAX);

        // Also test extract_track_samples with an extreme tfdt jump (0 -> u64::MAX).
        let mut mdhd_p = vec![0u8; 24];
        mdhd_p[12..16].copy_from_slice(&1000u32.to_be_bytes());
        let mut stsd_p = vec![0u8; 8];
        stsd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        stsd_p.extend_from_slice(&Mp4Box::new(*b"avc1", vec![0u8; 24]).serialize());
        let stbl = Mp4Box::new(*b"stbl", Mp4Box::new(*b"stsd", stsd_p).serialize());
        let mdia = Mp4Box::new(
            *b"mdia",
            serialize_children(&[
                Mp4Box::new(*b"mdhd", mdhd_p),
                Mp4Box::new(*b"minf", stbl.serialize()),
            ]),
        );
        let mut tkhd_p = vec![0u8; 84];
        tkhd_p[12..16].copy_from_slice(&1u32.to_be_bytes());
        let trak = Mp4Box::new(
            *b"trak",
            serialize_children(&[Mp4Box::new(*b"tkhd", tkhd_p), mdia]),
        );

        let make_frag = |tfdt: u64| -> Vec<u8> {
            let mut tfhd_p = vec![0u8; 8];
            tfhd_p[1] = 0x02;
            tfhd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
            let mut tfdt_p = vec![0u8; 12];
            tfdt_p[0] = 1;
            tfdt_p[4..12].copy_from_slice(&tfdt.to_be_bytes());
            let mut trun_p = vec![0, 0, 0x03, 0x00]; // duration | size
            trun_p.extend_from_slice(&1u32.to_be_bytes());
            trun_p.extend_from_slice(&512u32.to_be_bytes());
            trun_p.extend_from_slice(&8u32.to_be_bytes());
            let traf = Mp4Box::new(
                *b"traf",
                serialize_children(&[
                    Mp4Box::new(*b"tfhd", tfhd_p),
                    Mp4Box::new(*b"tfdt", tfdt_p),
                    Mp4Box::new(*b"trun", trun_p),
                ]),
            );
            let moof = Mp4Box::new(*b"moof", traf.serialize());
            let mdat = Mp4Box::new(*b"mdat", vec![0x42; 8]);
            serialize_children(&[moof, mdat])
        };
        let mut buf = make_frag(0);
        buf.extend_from_slice(&make_frag(u64::MAX));
        let mut cur = Cursor::new(&buf);
        let spans = scan_top_level_boxes(&mut cur).unwrap();
        let extracted = extract_track_samples(&mut cur, &spans, buf.len() as u64, &trak, &[])
            .unwrap()
            .unwrap();
        assert_eq!(extracted.samples.len(), 2);
    }
}
