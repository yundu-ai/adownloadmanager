//! ADTS AAC streaming framing parser -> raw AAC frames written directly to sink + compact sample table.

use std::io::{self, Write};

#[derive(Debug, Clone, Copy)]
pub(crate) struct AdtsConfig {
    pub audio_object_type: u8,
    pub sample_rate_idx: u8,
    pub sample_rate: u32,
    pub channels: u8,
}

pub(crate) struct PreparedAudioMeta {
    pub config: AdtsConfig,
    pub sample_sizes: Vec<u32>,
    pub total_samples: u64,
    pub mdat_bytes: u64,
}

const AAC_SAMPLE_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

#[derive(Default)]
pub(crate) struct StreamingAdtsWriter {
    config: Option<AdtsConfig>,
    pending: Vec<u8>,
    sample_sizes: Vec<u32>,
    mdat_bytes: u64,
}

impl StreamingAdtsWriter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn push_pes_payload<W: Write>(
        &mut self,
        payload: &[u8],
        sink: &mut W,
    ) -> io::Result<()> {
        if payload.is_empty() {
            return Ok(());
        }
        self.pending.extend_from_slice(payload);

        let mut pos = 0usize;
        while pos + 7 <= self.pending.len() {
            if self.pending[pos] != 0xFF || (self.pending[pos + 1] & 0xF0) != 0xF0 {
                pos += 1;
                continue;
            }
            let protection_absent = (self.pending[pos + 1] & 0x01) != 0;
            let header_len = if protection_absent { 7 } else { 9 };
            let frame_len = (((self.pending[pos + 3] & 0x03) as usize) << 11)
                | ((self.pending[pos + 4] as usize) << 3)
                | (((self.pending[pos + 5] & 0xE0) as usize) >> 5);

            if frame_len < header_len {
                pos += 1;
                continue;
            }
            if pos + frame_len > self.pending.len() {
                break;
            }

            if self.config.is_none() {
                let profile = (self.pending[pos + 2] >> 6) & 0x03;
                let freq_idx = (self.pending[pos + 2] >> 2) & 0x0F;
                let channels = ((self.pending[pos + 2] & 0x01) << 2)
                    | ((self.pending[pos + 3] >> 6) & 0x03);
                let sample_rate = AAC_SAMPLE_RATES
                    .get(freq_idx as usize)
                    .copied()
                    .unwrap_or(44100);
                self.config = Some(AdtsConfig {
                    audio_object_type: profile + 1,
                    sample_rate_idx: freq_idx,
                    sample_rate,
                    channels: channels.max(1),
                });
            }

            let raw_frame = &self.pending[pos + header_len..pos + frame_len];
            sink.write_all(raw_frame)?;
            self.sample_sizes.push(raw_frame.len() as u32);
            self.mdat_bytes += raw_frame.len() as u64;
            pos += frame_len;
        }

        if pos > 0 {
            self.pending.drain(..pos);
        }
        Ok(())
    }

    pub(crate) fn finish(self) -> Option<PreparedAudioMeta> {
        let config = self.config?;
        if self.sample_sizes.is_empty() {
            return None;
        }
        let total_samples = self.sample_sizes.len() as u64 * 1024;
        Some(PreparedAudioMeta {
            config,
            sample_sizes: self.sample_sizes,
            total_samples,
            mdat_bytes: self.mdat_bytes,
        })
    }
}
