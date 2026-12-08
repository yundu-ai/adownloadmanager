//! ADTS AAC framing parser -> Raw AAC frames + AudioSpecificConfig parameters.

use super::PesUnit;

#[derive(Debug, Clone)]
pub(crate) struct AudioSample {
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct AdtsConfig {
    pub audio_object_type: u8,
    pub sample_rate_idx: u8,
    pub sample_rate: u32,
    pub channels: u8,
}

pub(crate) struct PreparedAudioTrack {
    pub config: AdtsConfig,
    pub samples: Vec<AudioSample>,
    pub total_samples: u64,
}

const AAC_SAMPLE_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

pub(crate) fn build_audio_track_data(units: &[PesUnit]) -> Option<PreparedAudioTrack> {
    let mut raw_stream = Vec::new();
    for u in units {
        raw_stream.extend_from_slice(&u.payload);
    }

    let mut config: Option<AdtsConfig> = None;
    let mut samples = Vec::new();
    let mut pos = 0usize;

    while pos + 7 <= raw_stream.len() {
        if raw_stream[pos] != 0xFF || (raw_stream[pos + 1] & 0xF0) != 0xF0 {
            pos += 1;
            continue;
        }
        let protection_absent = (raw_stream[pos + 1] & 0x01) != 0;
        let header_len = if protection_absent { 7 } else { 9 };
        let frame_len = (((raw_stream[pos + 3] & 0x03) as usize) << 11)
            | ((raw_stream[pos + 4] as usize) << 3)
            | (((raw_stream[pos + 5] & 0xE0) as usize) >> 5);

        if frame_len < header_len || pos + frame_len > raw_stream.len() {
            break;
        }

        if config.is_none() {
            let profile = (raw_stream[pos + 2] >> 6) & 0x03;
            let freq_idx = (raw_stream[pos + 2] >> 2) & 0x0F;
            let channels =
                ((raw_stream[pos + 2] & 0x01) << 2) | ((raw_stream[pos + 3] >> 6) & 0x03);
            let sample_rate = AAC_SAMPLE_RATES
                .get(freq_idx as usize)
                .copied()
                .unwrap_or(44100);
            config = Some(AdtsConfig {
                audio_object_type: profile + 1,
                sample_rate_idx: freq_idx,
                sample_rate,
                channels: channels.max(1),
            });
        }

        samples.push(AudioSample {
            data: raw_stream[pos + header_len..pos + frame_len].to_vec(),
        });
        pos += frame_len;
    }

    let config = config?;
    if samples.is_empty() {
        return None;
    }
    let total_samples = samples.len() as u64 * 1024;
    Some(PreparedAudioTrack {
        config,
        samples,
        total_samples,
    })
}
