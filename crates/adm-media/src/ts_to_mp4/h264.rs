//! H.264 Annex-B -> AVCC conversion and SPS Exp-Golomb resolution parser.

use super::{PesUnit, TsToMp4Error};

#[derive(Debug, Clone)]
pub(crate) struct VideoSample {
    pub data: Vec<u8>,
    pub pts: u64,
    pub dts: u64,
    pub is_sync: bool,
}

pub(crate) struct PreparedVideoTrack {
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub samples: Vec<VideoSample>,
    pub durations: Vec<u32>,
    pub ctts_offsets: Option<Vec<i32>>,
    pub total_duration_90khz: u64,
}

pub(crate) fn build_video_track_data(units: &[PesUnit]) -> Result<PreparedVideoTrack, TsToMp4Error> {
    let mut sps: Option<Vec<u8>> = None;
    let mut pps: Option<Vec<u8>> = None;
    let mut samples = Vec::with_capacity(units.len());
    let mut fallback_ts = 0u64;

    for unit in units {
        let nalus = split_annex_b_nalus(&unit.payload);
        let mut avcc_sample = Vec::new();
        let mut is_sync = false;

        for nalu in nalus {
            if nalu.is_empty() {
                continue;
            }
            let nal_type = nalu[0] & 0x1F;
            match nal_type {
                7 => {
                    if sps.is_none() {
                        sps = Some(nalu.to_vec());
                    }
                }
                8 => {
                    if pps.is_none() {
                        pps = Some(nalu.to_vec());
                    }
                }
                9 => {}
                _ => {
                    if nal_type == 5 {
                        is_sync = true;
                    }
                    avcc_sample.extend_from_slice(&(nalu.len() as u32).to_be_bytes());
                    avcc_sample.extend_from_slice(nalu);
                }
            }
        }

        if !avcc_sample.is_empty() {
            let dts = unit.dts.or(unit.pts).unwrap_or(fallback_ts);
            let pts = unit.pts.unwrap_or(dts);
            fallback_ts = dts + 3000;
            samples.push(VideoSample {
                data: avcc_sample,
                pts,
                dts,
                is_sync,
            });
        }
    }

    let sps = sps.ok_or(TsToMp4Error::MissingSpsPps)?;
    let pps = pps.ok_or(TsToMp4Error::MissingSpsPps)?;
    if samples.is_empty() {
        return Err(TsToMp4Error::NoSupportedTracks);
    }

    let (width, height) = parse_h264_sps_dimensions(&sps).unwrap_or((1920, 1080));

    let mut durations = Vec::with_capacity(samples.len());
    let mut default_dur = 3000u32;
    for i in 0..samples.len() {
        let d = if i + 1 < samples.len() {
            let diff = samples[i + 1].dts.saturating_sub(samples[i].dts);
            if diff > 0 && diff < 90_000 * 10 {
                default_dur = diff as u32;
                diff as u32
            } else {
                default_dur
            }
        } else {
            default_dur
        };
        durations.push(d);
    }
    let total_duration_90khz: u64 = durations.iter().map(|&d| d as u64).sum();

    let has_ctts = samples.iter().any(|s| s.pts != s.dts);
    let ctts_offsets = if has_ctts {
        Some(
            samples
                .iter()
                .map(|s| s.pts.wrapping_sub(s.dts) as i64 as i32)
                .collect(),
        )
    } else {
        None
    };

    Ok(PreparedVideoTrack {
        sps,
        pps,
        width,
        height,
        samples,
        durations,
        ctts_offsets,
        total_duration_90khz,
    })
}

fn split_annex_b_nalus(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 {
            if i + 3 < data.len() && data[i + 2] == 0 && data[i + 3] == 1 {
                starts.push((i, 4));
                i += 4;
                continue;
            } else if data[i + 2] == 1 {
                starts.push((i, 3));
                i += 3;
                continue;
            }
        }
        i += 1;
    }

    let mut nalus = Vec::with_capacity(starts.len());
    for idx in 0..starts.len() {
        let nalu_start = starts[idx].0 + starts[idx].1;
        let nalu_end = if idx + 1 < starts.len() {
            starts[idx + 1].0
        } else {
            data.len()
        };
        if nalu_start < nalu_end {
            nalus.push(&data[nalu_start..nalu_end]);
        }
    }
    nalus
}

fn strip_epb(nalu: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nalu.len());
    let mut i = 0;
    while i < nalu.len() {
        if i + 2 < nalu.len() && nalu[i] == 0 && nalu[i + 1] == 0 && nalu[i + 2] == 3 {
            out.push(0);
            out.push(0);
            i += 3;
        } else {
            out.push(nalu[i]);
            i += 1;
        }
    }
    out
}

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    fn read_bit(&mut self) -> Option<u32> {
        let byte_idx = self.bit_pos / 8;
        let bit_idx = 7 - (self.bit_pos % 8);
        let b = *self.data.get(byte_idx)?;
        self.bit_pos += 1;
        Some(((b >> bit_idx) & 1) as u32)
    }

    fn read_bits(&mut self, n: usize) -> Option<u32> {
        let mut val = 0u32;
        for _ in 0..n {
            val = (val << 1) | self.read_bit()?;
        }
        Some(val)
    }

    fn read_ue(&mut self) -> Option<u32> {
        let mut zeros = 0usize;
        while self.read_bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        let suffix = self.read_bits(zeros)?;
        Some((1u32 << zeros) - 1 + suffix)
    }

    fn read_se(&mut self) -> Option<i32> {
        let code = self.read_ue()?;
        let val = ((code + 1) >> 1) as i32;
        Some(if code & 1 == 1 { val } else { -val })
    }
}

fn parse_h264_sps_dimensions(sps_nalu: &[u8]) -> Option<(u32, u32)> {
    if sps_nalu.len() < 4 {
        return None;
    }
    let rbsp = strip_epb(&sps_nalu[1..]);
    let mut br = BitReader::new(&rbsp);
    let profile_idc = br.read_bits(8)?;
    let _constraint_flags = br.read_bits(8)?;
    let _level_idc = br.read_bits(8)?;
    let _sps_id = br.read_ue()?;

    let mut chroma_format_idc = 1u32;
    if matches!(
        profile_idc,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134
    ) {
        chroma_format_idc = br.read_ue()?;
        if chroma_format_idc == 3 {
            let _ = br.read_bit()?;
        }
        let _ = br.read_ue()?;
        let _ = br.read_ue()?;
        let _ = br.read_bit()?;
        if br.read_bit()? == 1 {
            let count = if chroma_format_idc != 3 { 8 } else { 12 };
            for i in 0..count {
                if br.read_bit()? == 1 {
                    let size = if i < 6 { 16 } else { 64 };
                    let mut last_scale = 8i32;
                    let mut next_scale = 8i32;
                    for _ in 0..size {
                        if next_scale != 0 {
                            let delta = br.read_se()?;
                            next_scale = (last_scale + delta + 256) % 256;
                        }
                        last_scale = if next_scale == 0 { last_scale } else { next_scale };
                    }
                }
            }
        }
    }

    let _ = br.read_ue()?;
    let pic_order_cnt_type = br.read_ue()?;
    if pic_order_cnt_type == 0 {
        let _ = br.read_ue()?;
    } else if pic_order_cnt_type == 1 {
        let _ = br.read_bit()?;
        let _ = br.read_se()?;
        let _ = br.read_se()?;
        let num_ref = br.read_ue()?;
        for _ in 0..num_ref {
            let _ = br.read_se()?;
        }
    }
    let _ = br.read_ue()?;
    let _ = br.read_bit()?;
    let pic_width_in_mbs_minus1 = br.read_ue()?;
    let pic_height_in_map_units_minus1 = br.read_ue()?;
    let frame_mbs_only_flag = br.read_bit()?;
    if frame_mbs_only_flag == 0 {
        let _ = br.read_bit()?;
    }
    let _ = br.read_bit()?;
    let crop_flag = br.read_bit()?;
    let (crop_l, crop_r, crop_t, crop_b) = if crop_flag == 1 {
        (br.read_ue()?, br.read_ue()?, br.read_ue()?, br.read_ue()?)
    } else {
        (0, 0, 0, 0)
    };

    let (crop_unit_x, crop_unit_y) = match chroma_format_idc {
        0 => (1, 2 - frame_mbs_only_flag),
        1 => (2, 2 * (2 - frame_mbs_only_flag)),
        2 => (2, 2 - frame_mbs_only_flag),
        _ => (1, 2 - frame_mbs_only_flag),
    };

    let width = (pic_width_in_mbs_minus1 + 1) * 16 - (crop_l + crop_r) * crop_unit_x;
    let height = (2 - frame_mbs_only_flag) * (pic_height_in_map_units_minus1 + 1) * 16
        - (crop_t + crop_b) * crop_unit_y;
    Some((width, height))
}
