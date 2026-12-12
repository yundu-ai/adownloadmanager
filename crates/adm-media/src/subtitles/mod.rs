pub mod bilingual;
pub mod formatters;
pub mod naming;
pub mod parsers;
mod xml_ass;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use bilingual::merge_bilingual_cues;
pub use formatters::{format_srt, format_vtt};
pub use naming::{
    bilingual_subtitle_filename, sanitize_subtitle_stem, sidecar_subtitle_filename,
    standalone_subtitle_filename,
};
pub use parsers::{deduplicate_rolling_cues, detect_subtitle_format, parse_subtitle_cues};

#[derive(Debug, Error)]
pub enum SubtitleError {
    #[error("subtitle content is empty")]
    EmptyContent,
    #[error("failed to parse subtitle ({format}): {detail}")]
    Parse { format: String, detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleInputFormat {
    BilibiliBcc,
    YoutubeJson3,
    WebVtt,
    Srt,
    Ttml,
    Ass,
    Ssa,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleOutputFormat {
    #[default]
    Srt,
    Vtt,
    Raw,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedSubtitle {
    pub content: String,
    pub extension: String,
    pub cue_count: usize,
    pub preserved_raw: bool,
    pub detected_format: SubtitleInputFormat,
}

impl SubtitleInputFormat {
    pub fn raw_extension(self) -> &'static str {
        match self {
            Self::BilibiliBcc | Self::YoutubeJson3 => "json",
            Self::WebVtt => "vtt",
            Self::Srt => "srt",
            Self::Ttml => "ttml",
            Self::Ass => "ass",
            Self::Ssa => "ssa",
            Self::Unknown => "txt",
        }
    }
}

/// Normalize heterogeneous platform subtitle payloads into standard `.srt`/`.vtt` or preserved raw output.
/// `.ass`/`.ssa` styled tracks are preserved untouched unless `SubtitleOutputFormat::Raw` is explicitly overridden.
pub fn normalize_subtitle(
    raw: &str,
    format_hint: Option<&str>,
    target: SubtitleOutputFormat,
) -> Result<NormalizedSubtitle, SubtitleError> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(SubtitleError::EmptyContent);
    }

    let detected = detect_subtitle_format(trimmed, format_hint);

    if matches!(target, SubtitleOutputFormat::Raw)
        || matches!(detected, SubtitleInputFormat::Ass | SubtitleInputFormat::Ssa)
    {
        let cue_count = match detected {
            SubtitleInputFormat::Ass | SubtitleInputFormat::Ssa => trimmed
                .lines()
                .filter(|l| l.trim_start().starts_with("Dialogue:"))
                .count(),
            _ => parse_subtitle_cues(trimmed, detected)
                .map(|c| c.len())
                .unwrap_or(0),
        };
        return Ok(NormalizedSubtitle {
            content: raw.to_string(),
            extension: detected.raw_extension().to_string(),
            cue_count,
            preserved_raw: true,
            detected_format: detected,
        });
    }

    let raw_cues = parse_subtitle_cues(trimmed, detected)?;
    let cues = deduplicate_rolling_cues(raw_cues);
    if cues.is_empty() {
        return Err(SubtitleError::EmptyContent);
    }

    let (content, extension) = match target {
        SubtitleOutputFormat::Srt => (format_srt(&cues), "srt"),
        SubtitleOutputFormat::Vtt => (format_vtt(&cues), "vtt"),
        SubtitleOutputFormat::Raw => unreachable!(),
    };

    Ok(NormalizedSubtitle {
        content,
        extension: extension.to_string(),
        cue_count: cues.len(),
        preserved_raw: false,
        detected_format: detected,
    })
}
