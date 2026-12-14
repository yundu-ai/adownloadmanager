use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::dash::{parse_mpd, TrackKind};
use crate::hls::{parse_m3u8, HlsPlaylist};
use crate::pipeline::fetch::{build_headers, fetch_text_retry};
use crate::pipeline::hls_fetch::detect_hls_drm_method;
use crate::pipeline::{MediaDownloader, MediaPipelineError};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaVariantInfo {
    pub id: String,
    /// `"video"` | `"audio"` | `"subtitle"`
    pub kind: String,
    pub label: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<String>,
    pub bandwidth_bps: u64,
    pub codecs: Option<String>,
    pub language: Option<String>,
    pub estimated_bytes: Option<u64>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaProbeReport {
    pub protocol: String,
    pub manifest_url: String,
    pub duration_secs: Option<f64>,
    #[serde(default)]
    pub is_live: bool,
    pub video_variants: Vec<MediaVariantInfo>,
    pub audio_tracks: Vec<MediaVariantInfo>,
    pub subtitle_tracks: Vec<MediaVariantInfo>,
    pub is_drm_protected: bool,
    pub drm_systems: Vec<String>,
    pub drm_message: Option<String>,
}

impl MediaDownloader {
    /// Two-phase media inspection: fetch and parse an HLS `.m3u8` or DASH `.mpd` manifest
    /// without downloading media fragments, returning all selectable Media Variants and DRM status.
    pub async fn probe_manifest(
        &self,
        manifest_url: &str,
        headers_map: &HashMap<String, String>,
    ) -> Result<MediaProbeReport, MediaPipelineError> {
        let headers = build_headers(headers_map);
        let text = fetch_text_retry(&self.client, manifest_url, &headers, 2).await?;
        let trimmed = text.trim_start();

        if trimmed.starts_with("#EXTM3U") {
            let parsed = parse_m3u8(&text, manifest_url)?;
            match parsed {
                HlsPlaylist::Master(master) => {
                    let mut drm_systems = master.session_drm_systems.clone();
                    // Best-effort inspect first variant playlist to learn total duration, live status & media-level DRM.
                    let mut duration_secs: Option<f64> = None;
                    let mut is_live = false;
                    if let Some(first) = master.variants.first() {
                        if let Ok(sub_txt) =
                            fetch_text_retry(&self.client, &first.url, &headers, 1).await
                        {
                            if let Ok(HlsPlaylist::Media(sub_pl)) = parse_m3u8(&sub_txt, &first.url)
                            {
                                is_live = sub_pl.is_live();
                                if !is_live {
                                    let sum: f64 = sub_pl.segments.iter().map(|s| s.duration).sum();
                                    if sum > 0.0 {
                                        duration_secs = Some(sum);
                                    }
                                }
                                if let Some(m) = detect_hls_drm_method(&sub_pl) {
                                    if !drm_systems.contains(&m) {
                                        drm_systems.push(m);
                                    }
                                }
                            }
                        }
                    }

                    let video_variants = master
                        .variants
                        .iter()
                        .enumerate()
                        .map(|(idx, v)| {
                            let (w, h) = v.resolution.unzip();
                            let est = duration_secs
                                .filter(|_| v.bandwidth > 0)
                                .map(|d| ((v.bandwidth as f64 / 8.0) * d) as u64);
                            let label = format_video_label(w, h, v.bandwidth, v.codecs.as_deref());
                            MediaVariantInfo {
                                id: format!("hls_v_{idx}"),
                                kind: "video".into(),
                                label,
                                width: w,
                                height: h,
                                frame_rate: v.frame_rate.clone(),
                                bandwidth_bps: v.bandwidth,
                                codecs: v.codecs.clone(),
                                language: None,
                                estimated_bytes: est,
                                is_default: idx == 0,
                            }
                        })
                        .collect();

                    let audio_tracks = master
                        .audio_renditions
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.url.is_some())
                        .map(|(idx, r)| {
                            let label = match (&r.language, r.name.is_empty()) {
                                (Some(lang), false) => format!("{} ({lang})", r.name),
                                (Some(lang), true) => lang.clone(),
                                (None, false) => r.name.clone(),
                                (None, true) => format!("Audio #{idx}"),
                            };
                            MediaVariantInfo {
                                id: format!("hls_a_{idx}"),
                                kind: "audio".into(),
                                label,
                                width: None,
                                height: None,
                                frame_rate: None,
                                bandwidth_bps: 0,
                                codecs: None,
                                language: r.language.clone(),
                                estimated_bytes: None,
                                is_default: r.default,
                            }
                        })
                        .collect();

                    let subtitle_tracks = master
                        .subtitle_renditions
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.url.is_some())
                        .map(|(idx, r)| MediaVariantInfo {
                            id: format!("hls_s_{idx}"),
                            kind: "subtitle".into(),
                            label: if r.name.is_empty() {
                                r.language.clone().unwrap_or_else(|| format!("Sub #{idx}"))
                            } else {
                                r.name.clone()
                            },
                            width: None,
                            height: None,
                            frame_rate: None,
                            bandwidth_bps: 0,
                            codecs: None,
                            language: r.language.clone(),
                            estimated_bytes: None,
                            is_default: r.default,
                        })
                        .collect();

                    let is_drm = !drm_systems.is_empty();
                    let drm_message = format_drm_message(&drm_systems);
                    Ok(MediaProbeReport {
                        protocol: "HLS".into(),
                        manifest_url: manifest_url.to_string(),
                        duration_secs,
                        is_live,
                        video_variants,
                        audio_tracks,
                        subtitle_tracks,
                        is_drm_protected: is_drm,
                        drm_systems,
                        drm_message,
                    })
                }
                HlsPlaylist::Media(pl) => {
                    let is_live = pl.is_live();
                    let sum: f64 = pl.segments.iter().map(|s| s.duration).sum();
                    let duration_secs = (!is_live && sum > 0.0).then_some(sum);
                    let mut drm_systems = Vec::new();
                    if let Some(m) = detect_hls_drm_method(&pl) {
                        drm_systems.push(m);
                    }
                    let is_drm = !drm_systems.is_empty();
                    let drm_message = format_drm_message(&drm_systems);
                    Ok(MediaProbeReport {
                        protocol: "HLS".into(),
                        manifest_url: manifest_url.to_string(),
                        duration_secs,
                        is_live,
                        video_variants: vec![MediaVariantInfo {
                            id: "hls_v_0".into(),
                            kind: "video".into(),
                            label: format!("HLS Stream ({} fragments)", pl.segments.len()),
                            width: None,
                            height: None,
                            frame_rate: None,
                            bandwidth_bps: 0,
                            codecs: None,
                            language: None,
                            estimated_bytes: None,
                            is_default: true,
                        }],
                        audio_tracks: vec![],
                        subtitle_tracks: vec![],
                        is_drm_protected: is_drm,
                        drm_systems,
                        drm_message,
                    })
                }
            }
        } else if trimmed.starts_with('<') && trimmed.contains("<MPD") {
            let manifest = parse_mpd(&text, manifest_url)?;
            let is_live = manifest.is_dynamic;
            let dur = if is_live {
                None
            } else {
                manifest.media_presentation_duration_secs
            };
            let mut video_variants = Vec::new();
            let mut audio_tracks = Vec::new();
            let mut subtitle_tracks = Vec::new();

            for track in &manifest.tracks {
                let est = dur
                    .filter(|_| track.bandwidth > 0)
                    .map(|d| ((track.bandwidth as f64 / 8.0) * d) as u64);
                match track.kind {
                    TrackKind::Video => {
                        video_variants.push(MediaVariantInfo {
                            id: track.id.clone(),
                            kind: "video".into(),
                            label: format_video_label(
                                track.width,
                                track.height,
                                track.bandwidth,
                                track.codecs.as_deref(),
                            ),
                            width: track.width,
                            height: track.height,
                            frame_rate: track.frame_rate.clone(),
                            bandwidth_bps: track.bandwidth,
                            codecs: track.codecs.clone(),
                            language: track.language.clone(),
                            estimated_bytes: est,
                            is_default: false,
                        });
                    }
                    TrackKind::Audio => {
                        let kbps = track.bandwidth / 1000;
                        let lang = track.language.as_deref().unwrap_or("default");
                        let codec = track.codecs.as_deref().unwrap_or(&track.mime_type);
                        audio_tracks.push(MediaVariantInfo {
                            id: track.id.clone(),
                            kind: "audio".into(),
                            label: format!("{lang} — {kbps} kbps [{codec}]"),
                            width: None,
                            height: None,
                            frame_rate: None,
                            bandwidth_bps: track.bandwidth,
                            codecs: track.codecs.clone(),
                            language: track.language.clone(),
                            estimated_bytes: est,
                            is_default: false,
                        });
                    }
                    TrackKind::Subtitle => {
                        let lang = track.language.as_deref().unwrap_or(&track.id);
                        subtitle_tracks.push(MediaVariantInfo {
                            id: track.id.clone(),
                            kind: "subtitle".into(),
                            label: format!("{lang} [{}]", track.mime_type),
                            width: None,
                            height: None,
                            frame_rate: None,
                            bandwidth_bps: track.bandwidth,
                            codecs: track.codecs.clone(),
                            language: track.language.clone(),
                            estimated_bytes: est,
                            is_default: false,
                        });
                    }
                    TrackKind::Other => {}
                }
            }

            video_variants.sort_by(|a, b| {
                b.height
                    .unwrap_or(0)
                    .cmp(&a.height.unwrap_or(0))
                    .then_with(|| b.bandwidth_bps.cmp(&a.bandwidth_bps))
            });
            if let Some(first) = video_variants.first_mut() {
                first.is_default = true;
            }
            audio_tracks.sort_by(|a, b| b.bandwidth_bps.cmp(&a.bandwidth_bps));
            if let Some(first) = audio_tracks.first_mut() {
                first.is_default = true;
            }

            let drm_message = if manifest.is_drm_protected {
                format_drm_message(&manifest.drm_systems)
            } else {
                None
            };

            Ok(MediaProbeReport {
                protocol: "DASH".into(),
                manifest_url: manifest_url.to_string(),
                duration_secs: dur,
                is_live,
                video_variants,
                audio_tracks,
                subtitle_tracks,
                is_drm_protected: manifest.is_drm_protected,
                drm_systems: manifest.drm_systems,
                drm_message,
            })
        } else {
            Err(MediaPipelineError::Unsupported(
                "manifest is neither #EXTM3U (HLS) nor <MPD> (DASH)".into(),
            ))
        }
    }
}

fn format_drm_message(drm_systems: &[String]) -> Option<String> {
    if drm_systems.is_empty() {
        return None;
    }
    let joined = drm_systems.join(", ");
    Some(format!(
        "受 DRM 保护 ({joined})，无法下载 / DRM protected ({joined}), cannot download"
    ))
}

fn format_video_label(
    w: Option<u32>,
    h: Option<u32>,
    bandwidth_bps: u64,
    codecs: Option<&str>,
) -> String {
    let res = match (w, h) {
        (Some(w), Some(h)) => format!("{h}p ({w}x{h})"),
        (None, Some(h)) => format!("{h}p"),
        _ => "Video".to_string(),
    };
    let bw = if bandwidth_bps >= 1_000_000 {
        format!("{:.1} Mbps", bandwidth_bps as f64 / 1_000_000.0)
    } else if bandwidth_bps > 0 {
        format!("{} kbps", bandwidth_bps / 1000)
    } else {
        String::new()
    };
    let codec = codecs.unwrap_or("");
    match (bw.is_empty(), codec.is_empty()) {
        (false, false) => format!("{res} · {bw} [{codec}]"),
        (false, true) => format!("{res} · {bw}"),
        (true, false) => format!("{res} [{codec}]"),
        (true, true) => res,
    }
}
