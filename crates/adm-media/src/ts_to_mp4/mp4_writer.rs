//! Faststart ISO-BMFF (MP4) box assembly (`ftyp` + `moov` + `mdat`).

use crate::mp4_mux::Mp4Box;

use super::adts::PreparedAudioTrack;
use super::h264::PreparedVideoTrack;

pub(crate) fn assemble_mp4(
    video: Option<&PreparedVideoTrack>,
    audio: Option<&PreparedAudioTrack>,
) -> Vec<u8> {
    let ftyp = {
        let mut p = Vec::new();
        p.extend_from_slice(b"isom");
        p.extend_from_slice(&0x0000_0200u32.to_be_bytes());
        p.extend_from_slice(b"isomiso2avc1mp41");
        Mp4Box::new(*b"ftyp", p).serialize()
    };

    let mut mdat_payload = Vec::new();
    let video_rel_offset = 0u64;
    if let Some(v) = video {
        for s in &v.samples {
            mdat_payload.extend_from_slice(&s.data);
        }
    }
    let audio_rel_offset = mdat_payload.len() as u64;
    if let Some(a) = audio {
        for s in &a.samples {
            mdat_payload.extend_from_slice(&s.data);
        }
    }

    let video_dur_ms = video
        .map(|v| (v.total_duration_90khz * 1000) / 90_000)
        .unwrap_or(0);
    let audio_dur_ms = audio
        .map(|a| (a.total_samples * 1000) / a.config.sample_rate as u64)
        .unwrap_or(0);
    let movie_dur_ms = video_dur_ms.max(audio_dur_ms).max(1) as u32;

    let moov_pass1 = build_moov(video, audio, movie_dur_ms, 0, 0);
    let mdat_header_size = if mdat_payload.len() as u64 + 8 <= u32::MAX as u64 {
        8u64
    } else {
        16u64
    };
    let mdat_data_start = ftyp.len() as u64 + moov_pass1.len() as u64 + mdat_header_size;

    let moov = build_moov(
        video,
        audio,
        movie_dur_ms,
        mdat_data_start + video_rel_offset,
        mdat_data_start + audio_rel_offset,
    );
    debug_assert_eq!(moov.len(), moov_pass1.len());

    let mdat = Mp4Box::new(*b"mdat", mdat_payload).serialize();

    let mut out = Vec::with_capacity(ftyp.len() + moov.len() + mdat.len());
    out.extend_from_slice(&ftyp);
    out.extend_from_slice(&moov);
    out.extend_from_slice(&mdat);
    out
}

fn build_moov(
    video: Option<&PreparedVideoTrack>,
    audio: Option<&PreparedAudioTrack>,
    movie_dur_ms: u32,
    video_chunk_offset: u64,
    audio_chunk_offset: u64,
) -> Vec<u8> {
    let mut next_track_id = 1u32;
    let mut children = Vec::new();
    if let Some(v) = video {
        children.push(build_video_trak(v, next_track_id, movie_dur_ms, video_chunk_offset));
        next_track_id += 1;
    }
    if let Some(a) = audio {
        children.push(build_audio_trak(a, next_track_id, movie_dur_ms, audio_chunk_offset));
        next_track_id += 1;
    }
    let mut moov_payload = build_mvhd(1000, movie_dur_ms, next_track_id);
    for c in children {
        moov_payload.extend_from_slice(&c);
    }
    Mp4Box::new(*b"moov", moov_payload).serialize()
}

fn build_mvhd(timescale: u32, duration: u32, next_track_id: u32) -> Vec<u8> {
    let mut p = Vec::with_capacity(100);
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&timescale.to_be_bytes());
    p.extend_from_slice(&duration.to_be_bytes());
    p.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    p.extend_from_slice(&0x0100u16.to_be_bytes());
    p.extend_from_slice(&[0u8; 10]);
    write_unity_matrix(&mut p);
    p.extend_from_slice(&[0u8; 24]);
    p.extend_from_slice(&next_track_id.to_be_bytes());
    Mp4Box::new(*b"mvhd", p).serialize()
}

fn build_tkhd(track_id: u32, duration_ms: u32, width: u32, height: u32, is_audio: bool) -> Vec<u8> {
    let mut p = Vec::with_capacity(84);
    p.extend_from_slice(&0x0000_0003u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&track_id.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&duration_ms.to_be_bytes());
    p.extend_from_slice(&[0u8; 8]);
    p.extend_from_slice(&0u16.to_be_bytes());
    p.extend_from_slice(&(if is_audio { 1u16 } else { 0u16 }).to_be_bytes());
    p.extend_from_slice(&(if is_audio { 0x0100u16 } else { 0u16 }).to_be_bytes());
    p.extend_from_slice(&0u16.to_be_bytes());
    write_unity_matrix(&mut p);
    p.extend_from_slice(&(width << 16).to_be_bytes());
    p.extend_from_slice(&(height << 16).to_be_bytes());
    Mp4Box::new(*b"tkhd", p).serialize()
}

fn build_mdhd(timescale: u32, duration: u32) -> Vec<u8> {
    let mut p = Vec::with_capacity(24);
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&timescale.to_be_bytes());
    p.extend_from_slice(&duration.to_be_bytes());
    p.extend_from_slice(&0x55C4u16.to_be_bytes());
    p.extend_from_slice(&0u16.to_be_bytes());
    Mp4Box::new(*b"mdhd", p).serialize()
}

fn build_hdlr(handler_type: &[u8; 4], name: &[u8]) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(handler_type);
    p.extend_from_slice(&[0u8; 12]);
    p.extend_from_slice(name);
    p.push(0);
    Mp4Box::new(*b"hdlr", p).serialize()
}

fn build_dinf() -> Vec<u8> {
    let url_box = Mp4Box::new(*b"url ", 0x0000_0001u32.to_be_bytes().to_vec()).serialize();
    let mut dref_p = Vec::new();
    dref_p.extend_from_slice(&0u32.to_be_bytes());
    dref_p.extend_from_slice(&1u32.to_be_bytes());
    dref_p.extend_from_slice(&url_box);
    Mp4Box::new(*b"dinf", Mp4Box::new(*b"dref", dref_p).serialize()).serialize()
}

fn build_video_trak(
    v: &PreparedVideoTrack,
    track_id: u32,
    movie_dur_ms: u32,
    chunk_offset: u64,
) -> Vec<u8> {
    let tkhd = build_tkhd(track_id, movie_dur_ms, v.width, v.height, false);
    let mdhd = build_mdhd(90_000, v.total_duration_90khz as u32);
    let hdlr = build_hdlr(b"vide", b"VideoHandler");

    let mut vmhd_p = vec![0u8; 12];
    vmhd_p[3] = 1;
    let vmhd = Mp4Box::new(*b"vmhd", vmhd_p).serialize();

    let mut avcc_p = vec![
        1,
        *v.sps.get(1).unwrap_or(&0x42),
        *v.sps.get(2).unwrap_or(&0x00),
        *v.sps.get(3).unwrap_or(&0x1F),
        0xFF,
        0xE1,
    ];
    avcc_p.extend_from_slice(&(v.sps.len() as u16).to_be_bytes());
    avcc_p.extend_from_slice(&v.sps);
    avcc_p.push(1);
    avcc_p.extend_from_slice(&(v.pps.len() as u16).to_be_bytes());
    avcc_p.extend_from_slice(&v.pps);
    let avcc = Mp4Box::new(*b"avcC", avcc_p).serialize();

    let mut avc1_p = Vec::new();
    avc1_p.extend_from_slice(&[0u8; 6]);
    avc1_p.extend_from_slice(&1u16.to_be_bytes());
    avc1_p.extend_from_slice(&[0u8; 16]);
    avc1_p.extend_from_slice(&(v.width as u16).to_be_bytes());
    avc1_p.extend_from_slice(&(v.height as u16).to_be_bytes());
    avc1_p.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    avc1_p.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    avc1_p.extend_from_slice(&0u32.to_be_bytes());
    avc1_p.extend_from_slice(&1u16.to_be_bytes());
    avc1_p.extend_from_slice(&[0u8; 32]);
    avc1_p.extend_from_slice(&0x0018u16.to_be_bytes());
    avc1_p.extend_from_slice(&0xFFFFu16.to_be_bytes());
    avc1_p.extend_from_slice(&avcc);
    let avc1 = Mp4Box::new(*b"avc1", avc1_p).serialize();

    let mut stsd_p = Vec::new();
    stsd_p.extend_from_slice(&0u32.to_be_bytes());
    stsd_p.extend_from_slice(&1u32.to_be_bytes());
    stsd_p.extend_from_slice(&avc1);
    let stsd = Mp4Box::new(*b"stsd", stsd_p).serialize();

    let stts = build_stts_rle(&v.durations);
    let ctts = v.ctts_offsets.as_deref().map(build_ctts_rle);
    let sync_indices: Vec<u32> = v
        .samples
        .iter()
        .enumerate()
        .filter(|(_, s)| s.is_sync)
        .map(|(i, _)| (i + 1) as u32)
        .collect();
    let stss = build_stss(&sync_indices);
    let stsc = build_single_chunk_stsc(v.samples.len() as u32);
    let sizes: Vec<u32> = v.samples.iter().map(|s| s.data.len() as u32).collect();
    let stsz = build_stsz(&sizes);
    let co = build_co64_single(chunk_offset);

    let mut stbl_p = Vec::new();
    stbl_p.extend_from_slice(&stsd);
    stbl_p.extend_from_slice(&stts);
    if let Some(c) = ctts {
        stbl_p.extend_from_slice(&c);
    }
    if !sync_indices.is_empty() {
        stbl_p.extend_from_slice(&stss);
    }
    stbl_p.extend_from_slice(&stsc);
    stbl_p.extend_from_slice(&stsz);
    stbl_p.extend_from_slice(&co);
    let stbl = Mp4Box::new(*b"stbl", stbl_p).serialize();

    let mut minf_p = Vec::new();
    minf_p.extend_from_slice(&vmhd);
    minf_p.extend_from_slice(&build_dinf());
    minf_p.extend_from_slice(&stbl);
    let minf = Mp4Box::new(*b"minf", minf_p).serialize();

    let mut mdia_p = Vec::new();
    mdia_p.extend_from_slice(&mdhd);
    mdia_p.extend_from_slice(&hdlr);
    mdia_p.extend_from_slice(&minf);
    let mdia = Mp4Box::new(*b"mdia", mdia_p).serialize();

    let mut trak_p = Vec::new();
    trak_p.extend_from_slice(&tkhd);
    trak_p.extend_from_slice(&mdia);
    Mp4Box::new(*b"trak", trak_p).serialize()
}

fn build_audio_trak(
    a: &PreparedAudioTrack,
    track_id: u32,
    movie_dur_ms: u32,
    chunk_offset: u64,
) -> Vec<u8> {
    let tkhd = build_tkhd(track_id, movie_dur_ms, 0, 0, true);
    let mdhd = build_mdhd(a.config.sample_rate, a.total_samples as u32);
    let hdlr = build_hdlr(b"soun", b"SoundHandler");
    let smhd = Mp4Box::new(*b"smhd", vec![0u8; 8]).serialize();

    let asc0 = (a.config.audio_object_type << 3) | ((a.config.sample_rate_idx >> 1) & 0x07);
    let asc1 = ((a.config.sample_rate_idx & 0x01) << 7) | ((a.config.channels & 0x0F) << 3);

    let mut esds_p = Vec::new();
    esds_p.extend_from_slice(&0u32.to_be_bytes());
    esds_p.extend_from_slice(&[0x03, 25, 0x00, 0x02, 0x00]);
    esds_p.extend_from_slice(&[
        0x04, 17, 0x40, 0x15, 0x00, 0x00, 0x00, 0x00, 0x01, 0xF4, 0x00, 0x00, 0x01, 0xF4, 0x00,
    ]);
    esds_p.extend_from_slice(&[0x05, 2, asc0, asc1]);
    esds_p.extend_from_slice(&[0x06, 1, 0x02]);
    let esds = Mp4Box::new(*b"esds", esds_p).serialize();

    let mut mp4a_p = Vec::new();
    mp4a_p.extend_from_slice(&[0u8; 6]);
    mp4a_p.extend_from_slice(&1u16.to_be_bytes());
    mp4a_p.extend_from_slice(&[0u8; 8]);
    mp4a_p.extend_from_slice(&(a.config.channels as u16).to_be_bytes());
    mp4a_p.extend_from_slice(&16u16.to_be_bytes());
    mp4a_p.extend_from_slice(&0u32.to_be_bytes());
    mp4a_p.extend_from_slice(&(a.config.sample_rate << 16).to_be_bytes());
    mp4a_p.extend_from_slice(&esds);
    let mp4a = Mp4Box::new(*b"mp4a", mp4a_p).serialize();

    let mut stsd_p = Vec::new();
    stsd_p.extend_from_slice(&0u32.to_be_bytes());
    stsd_p.extend_from_slice(&1u32.to_be_bytes());
    stsd_p.extend_from_slice(&mp4a);
    let stsd = Mp4Box::new(*b"stsd", stsd_p).serialize();

    let mut stts_p = Vec::new();
    stts_p.extend_from_slice(&0u32.to_be_bytes());
    stts_p.extend_from_slice(&1u32.to_be_bytes());
    stts_p.extend_from_slice(&(a.samples.len() as u32).to_be_bytes());
    stts_p.extend_from_slice(&1024u32.to_be_bytes());
    let stts = Mp4Box::new(*b"stts", stts_p).serialize();

    let stsc = build_single_chunk_stsc(a.samples.len() as u32);
    let sizes: Vec<u32> = a.samples.iter().map(|s| s.data.len() as u32).collect();
    let stsz = build_stsz(&sizes);
    let co = build_co64_single(chunk_offset);

    let mut stbl_p = Vec::new();
    stbl_p.extend_from_slice(&stsd);
    stbl_p.extend_from_slice(&stts);
    stbl_p.extend_from_slice(&stsc);
    stbl_p.extend_from_slice(&stsz);
    stbl_p.extend_from_slice(&co);
    let stbl = Mp4Box::new(*b"stbl", stbl_p).serialize();

    let mut minf_p = Vec::new();
    minf_p.extend_from_slice(&smhd);
    minf_p.extend_from_slice(&build_dinf());
    minf_p.extend_from_slice(&stbl);
    let minf = Mp4Box::new(*b"minf", minf_p).serialize();

    let mut mdia_p = Vec::new();
    mdia_p.extend_from_slice(&mdhd);
    mdia_p.extend_from_slice(&hdlr);
    mdia_p.extend_from_slice(&minf);
    let mdia = Mp4Box::new(*b"mdia", mdia_p).serialize();

    let mut trak_p = Vec::new();
    trak_p.extend_from_slice(&tkhd);
    trak_p.extend_from_slice(&mdia);
    Mp4Box::new(*b"trak", trak_p).serialize()
}

fn build_stts_rle(durations: &[u32]) -> Vec<u8> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &d in durations {
        if let Some(last) = runs.last_mut() {
            if last.1 == d {
                last.0 += 1;
                continue;
            }
        }
        runs.push((1, d));
    }
    let mut p = Vec::with_capacity(8 + runs.len() * 8);
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&(runs.len() as u32).to_be_bytes());
    for (cnt, delta) in runs {
        p.extend_from_slice(&cnt.to_be_bytes());
        p.extend_from_slice(&delta.to_be_bytes());
    }
    Mp4Box::new(*b"stts", p).serialize()
}

fn build_ctts_rle(offsets: &[i32]) -> Vec<u8> {
    let mut runs: Vec<(u32, i32)> = Vec::new();
    for &o in offsets {
        if let Some(last) = runs.last_mut() {
            if last.1 == o {
                last.0 += 1;
                continue;
            }
        }
        runs.push((1, o));
    }
    let mut p = Vec::with_capacity(8 + runs.len() * 8);
    p.extend_from_slice(&0x0100_0000u32.to_be_bytes());
    p.extend_from_slice(&(runs.len() as u32).to_be_bytes());
    for (cnt, off) in runs {
        p.extend_from_slice(&cnt.to_be_bytes());
        p.extend_from_slice(&off.to_be_bytes());
    }
    Mp4Box::new(*b"ctts", p).serialize()
}

fn build_stss(sync_indices: &[u32]) -> Vec<u8> {
    let mut p = Vec::with_capacity(8 + sync_indices.len() * 4);
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&(sync_indices.len() as u32).to_be_bytes());
    for &idx in sync_indices {
        p.extend_from_slice(&idx.to_be_bytes());
    }
    Mp4Box::new(*b"stss", p).serialize()
}

fn build_single_chunk_stsc(sample_count: u32) -> Vec<u8> {
    let mut p = Vec::with_capacity(20);
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&1u32.to_be_bytes());
    p.extend_from_slice(&1u32.to_be_bytes());
    p.extend_from_slice(&sample_count.to_be_bytes());
    p.extend_from_slice(&1u32.to_be_bytes());
    Mp4Box::new(*b"stsc", p).serialize()
}

fn build_stsz(sizes: &[u32]) -> Vec<u8> {
    let mut p = Vec::with_capacity(12 + sizes.len() * 4);
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&(sizes.len() as u32).to_be_bytes());
    for &sz in sizes {
        p.extend_from_slice(&sz.to_be_bytes());
    }
    Mp4Box::new(*b"stsz", p).serialize()
}

fn build_co64_single(offset: u64) -> Vec<u8> {
    let mut p = Vec::with_capacity(16);
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&1u32.to_be_bytes());
    p.extend_from_slice(&offset.to_be_bytes());
    Mp4Box::new(*b"co64", p).serialize()
}

fn write_unity_matrix(p: &mut Vec<u8>) {
    for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        p.extend_from_slice(&v.to_be_bytes());
    }
}
