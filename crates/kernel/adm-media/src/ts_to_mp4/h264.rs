//! Streaming H.264 Annex-B -> AVCC writer and SPS Exp-Golomb resolution parser.

use std::io::{self, Write};

use super::{PesUnit, TsToMp4Error};

#[derive(Debug, Clone, Copy)]
struct VideoSampleMeta {
    size: u32,
    pts: u64,
    dts: u64,
    is_sync: bool,
}

pub(crate) struct PreparedVideoMeta {
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub sample_sizes: Vec<u32>,
    pub sync_indices: Vec<u32>,
    pub durations: Vec<u32>,
    pub ctts_offsets: Option<Vec<i32>>,
    pub total_duration_90khz: u64,
    pub mdat_bytes: u64,
}

#[derive(Default)]
pub(crate) struct StreamingH264Writer {
    sps: Option<Vec<u8>>,
    pps: Option<Vec<u8>>,
    samples: Vec<VideoSampleMeta>,
    fallback_ts: u64,
    mdat_bytes: u64,
}

impl StreamingH264Writer {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn push_pes<W: Write>(&mut self, unit: &PesUnit, sink: &mut W) -> io::Result<()> {
        let nalus = split_annex_b_nalus(&unit.payload);
        let mut sample_size = 0u32;
        let mut is_sync = false;

        for nalu in nalus {
            if nalu.is_empty() {
                continue;
            }
            let nal_type = nalu[0] & 0x1F;
            match nal_type {
                7 => {
                    if self.sps.is_none() {
                        self.sps = Some(nalu.to_vec());
                    }
                }
                8 => {
                    if self.pps.is_none() {
                        self.pps = Some(nalu.to_vec());
                    }
                }
                9 => {}
                _ => {
                    if nal_type == 5 {
                        is_sync = true;
                    }
                    let nalu_len = nalu.len() as u32;
                    sink.write_all(&nalu_len.to_be_bytes())?;
                    sink.write_all(nalu)?;
                    sample_size = sample_size.saturating_add(4 + nalu_len);
                }
            }
        }

        if sample_size > 0 {
            let dts = unit.dts.or(unit.pts).unwrap_or(self.fallback_ts);
            let pts = unit.pts.unwrap_or(dts);
            self.fallback_ts = dts + 3000;
            self.samples.push(VideoSampleMeta {
                size: sample_size,
                pts,
                dts,
                is_sync,
            });
            self.mdat_bytes += sample_size as u64;
        }
        Ok(())
    }

    pub(crate) fn has_samples(&self) -> bool {
        !self.samples.is_empty()
    }

    pub(crate) fn finish(self) -> Result<PreparedVideoMeta, TsToMp4Error> {
        let sps = self.sps.ok_or(TsToMp4Error::MissingSpsPps)?;
        let pps = self.pps.ok_or(TsToMp4Error::MissingSpsPps)?;
        if self.samples.is_empty() {
            return Err(TsToMp4Error::NoSupportedTracks);
        }

        let (width, height) = parse_h264_sps_dimensions(&sps).unwrap_or((1920, 1080));

        let mut durations = Vec::with_capacity(self.samples.len());
        let mut default_dur = 3000u32;
        for i in 0..self.samples.len() {
            let d = if i + 1 < self.samples.len() {
                let diff = self.samples[i + 1].dts.saturating_sub(self.samples[i].dts);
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

        let has_ctts = self.samples.iter().any(|s| s.pts != s.dts);
        let ctts_offsets = if has_ctts {
            Some(
                self.samples
                    .iter()
                    .map(|s| s.pts.wrapping_sub(s.dts) as i64 as i32)
                    .collect(),
            )
        } else {
            None
        };

        let sample_sizes: Vec<u32> = self.samples.iter().map(|s| s.size).collect();
        let sync_indices: Vec<u32> = self
            .samples
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_sync)
            .map(|(i, _)| (i + 1) as u32)
            .collect();

        Ok(PreparedVideoMeta {
            sps,
            pps,
            width,
            height,
            sample_sizes,
            sync_indices,
            durations,
            ctts_offsets,
            total_duration_90khz,
            mdat_bytes: self.mdat_bytes,
        })
    }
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
        ((1u32 << zeros) - 1).checked_add(suffix)
    }

    fn read_se(&mut self) -> Option<i32> {
        let code = self.read_ue()?;
        let mag = ((code as u64 + 1) >> 1) as i64;
        let signed = if code & 1 == 1 { mag } else { -mag };
        i32::try_from(signed).ok()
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
                            next_scale = last_scale
                                .checked_add(delta)?
                                .checked_add(256)?
                                .rem_euclid(256);
                        }
                        last_scale = if next_scale == 0 {
                            last_scale
                        } else {
                            next_scale
                        };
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

    let raw_w = pic_width_in_mbs_minus1.checked_add(1)?.checked_mul(16)?;
    let crop_w = crop_l.checked_add(crop_r)?.checked_mul(crop_unit_x)?;
    let width = raw_w.checked_sub(crop_w)?;

    let raw_h = (2u32.checked_sub(frame_mbs_only_flag)?)
        .checked_mul(pic_height_in_map_units_minus1.checked_add(1)?)?
        .checked_mul(16)?;
    let crop_h = crop_t.checked_add(crop_b)?.checked_mul(crop_unit_y)?;
    let height = raw_h.checked_sub(crop_h)?;

    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct BitWriter {
        buf: Vec<u8>,
        cur: u8,
        bits: u8,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                buf: Vec::new(),
                cur: 0,
                bits: 0,
            }
        }
        fn write_bit(&mut self, b: u32) {
            self.cur = (self.cur << 1) | ((b & 1) as u8);
            self.bits += 1;
            if self.bits == 8 {
                self.buf.push(self.cur);
                self.cur = 0;
                self.bits = 0;
            }
        }
        fn write_bits(&mut self, val: u32, n: usize) {
            for i in (0..n).rev() {
                self.write_bit((val >> i) & 1);
            }
        }
        fn write_ue(&mut self, val: u32) {
            let code = val as u64 + 1;
            let len = 64 - code.leading_zeros() as usize;
            let zeros = len - 1;
            for _ in 0..zeros {
                self.write_bit(0);
            }
            for i in (0..len).rev() {
                self.write_bit(((code >> i) & 1) as u32);
            }
        }
        fn finish(mut self) -> Vec<u8> {
            if self.bits > 0 {
                self.buf.push(self.cur << (8 - self.bits));
            }
            self.buf
        }
    }

    fn build_baseline_sps(w_mbs_m1: u32, h_mbs_m1: u32, crop: Option<(u32, u32, u32, u32)>) -> Vec<u8> {
        let mut bw = BitWriter::new();
        bw.write_bits(0x67, 8); // NAL header (SPS)
        bw.write_bits(66, 8); // profile_idc (Baseline)
        bw.write_bits(0, 8); // constraint flags
        bw.write_bits(30, 8); // level_idc
        bw.write_ue(0); // sps_id
        bw.write_ue(0); // log2_max_frame_num_minus4
        bw.write_ue(0); // pic_order_cnt_type
        bw.write_ue(0); // log2_max_pic_order_cnt_lsb_minus4
        bw.write_ue(1); // max_num_ref_frames
        bw.write_bit(0); // gaps_in_frame_num_value_allowed_flag
        bw.write_ue(w_mbs_m1);
        bw.write_ue(h_mbs_m1);
        bw.write_bit(1); // frame_mbs_only_flag
        bw.write_bit(1); // direct_8x8_inference_flag
        if let Some((l, r, t, b)) = crop {
            bw.write_bit(1);
            bw.write_ue(l);
            bw.write_ue(r);
            bw.write_ue(t);
            bw.write_ue(b);
        } else {
            bw.write_bit(0);
        }
        bw.finish()
    }

    #[test]
    fn sps_parser_rejects_excessive_crop_and_dimension_overflow() {
        let valid = build_baseline_sps(19, 14, None);
        assert_eq!(parse_h264_sps_dimensions(&valid), Some((320, 240)));

        // Width = 16px, crop_l = 10 -> 10 * crop_unit_x(2) = 20 -> 16 - 20 underflow.
        let excessive_crop = build_baseline_sps(0, 0, Some((10, 0, 0, 0)));
        assert_eq!(parse_h264_sps_dimensions(&excessive_crop), None);

        // Huge pic_width_in_mbs_minus1 -> (w + 1) * 16 overflows u32.
        let huge_width = build_baseline_sps(0x2000_0000, 0, None);
        assert_eq!(parse_h264_sps_dimensions(&huge_width), None);
    }
}
