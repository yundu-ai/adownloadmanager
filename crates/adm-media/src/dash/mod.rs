mod parse_helpers;
pub mod sidx;
mod template;

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

use parse_helpers::{
    classify_drm_scheme, classify_track, local_name, parse_rep_attrs, parse_segment_base_attrs,
    parse_segment_template_attrs, parse_timeline_s, record_drm, resolve_base_chain, xml_attr,
};
pub use sidx::{build_sidx_v0_box, parse_byte_range_attr, parse_sidx_subsegment_ranges};
pub use template::parse_iso8601_duration;
use template::{expand_segment_template, SegmentTemplateRaw};

#[derive(Debug, Error)]
pub enum DashError {
    #[error("XML parse error: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("URL error: {0}")]
    Url(#[from] url::ParseError),
    #[error("invalid MPD manifest: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashManifest {
    pub media_presentation_duration_secs: Option<f64>,
    pub tracks: Vec<DashTrack>,
    #[serde(default)]
    pub is_drm_protected: bool,
    #[serde(default)]
    pub drm_systems: Vec<String>,
}

impl DashManifest {
    pub fn best_video_and_audio(&self) -> (Option<&DashTrack>, Option<&DashTrack>) {
        let best_video = self
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Video)
            .max_by_key(|t| t.bandwidth);
        let best_audio = self
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Audio)
            .max_by_key(|t| t.bandwidth);
        (best_video, best_audio)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashSegmentBase {
    pub base_url: String,
    pub init_range: Option<(u64, u64)>,
    pub index_range: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashTrack {
    pub id: String,
    pub kind: TrackKind,
    pub mime_type: String,
    pub codecs: Option<String>,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    #[serde(default)]
    pub frame_rate: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    pub init_url: Option<String>,
    pub segment_urls: Vec<String>,
    #[serde(default)]
    pub segment_base: Option<DashSegmentBase>,
    #[serde(default)]
    pub is_drm_protected: bool,
}

#[derive(Debug, Clone, Default)]
pub(super) struct SegmentListRaw {
    pub init_url: Option<String>,
    pub segments: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct SegmentBaseRaw {
    pub index_range: Option<(u64, u64)>,
    pub init_range: Option<(u64, u64)>,
    pub init_source_url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct RepRaw {
    pub id: String,
    pub mime_type: Option<String>,
    pub codecs: Option<String>,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<String>,
    pub base_url: Option<String>,
    pub template: Option<SegmentTemplateRaw>,
    pub list: Option<SegmentListRaw>,
    pub seg_base: Option<SegmentBaseRaw>,
    pub drm_systems: Vec<String>,
}

pub fn parse_mpd(xml: &str, mpd_url: &str) -> Result<DashManifest, DashError> {
    let root_base = Url::parse(mpd_url)?;
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut duration_secs: Option<f64> = None;
    let mut mpd_base_url: Option<String> = None;
    let mut period_base_url: Option<String> = None;
    let mut adapt_base_url: Option<String> = None;

    let mut adapt_mime: Option<String> = None;
    let mut adapt_content_type: Option<String> = None;
    let mut adapt_codecs: Option<String> = None;
    let mut adapt_lang: Option<String> = None;
    let mut adapt_template: Option<SegmentTemplateRaw> = None;
    let mut adapt_seg_base: Option<SegmentBaseRaw> = None;
    let mut adapt_drm: Vec<String> = Vec::new();
    let mut adapt_reps: Vec<RepRaw> = Vec::new();

    let mut current_rep: Option<RepRaw> = None;
    let mut current_template: Option<SegmentTemplateRaw> = None;
    let mut current_list: Option<SegmentListRaw> = None;
    let mut current_seg_base: Option<SegmentBaseRaw> = None;

    let mut scope_stack: Vec<String> = Vec::new();
    let mut reading_base_url = false;
    let mut tracks: Vec<DashTrack> = Vec::new();
    let mut all_drm: Vec<String> = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(ref e) => {
                let tag = local_name(e.name().as_ref());
                scope_stack.push(tag.clone());
                match tag.as_str() {
                    "MPD" => {
                        if let Some(d) = xml_attr(e, "mediaPresentationDuration") {
                            duration_secs = parse_iso8601_duration(&d);
                        }
                    }
                    "BaseURL" => reading_base_url = true,
                    "AdaptationSet" => {
                        adapt_mime = xml_attr(e, "mimeType");
                        adapt_content_type = xml_attr(e, "contentType");
                        adapt_codecs = xml_attr(e, "codecs");
                        adapt_lang = xml_attr(e, "lang");
                        adapt_base_url = None;
                        adapt_template = None;
                        adapt_seg_base = None;
                        adapt_drm.clear();
                        adapt_reps.clear();
                    }
                    "ContentProtection" => {
                        if let Some(drm) = classify_drm_scheme(e) {
                            record_drm(&mut all_drm, &drm);
                            if let Some(rep) = current_rep.as_mut() {
                                record_drm(&mut rep.drm_systems, &drm);
                            } else {
                                record_drm(&mut adapt_drm, &drm);
                            }
                        }
                    }
                    "Representation" => current_rep = Some(parse_rep_attrs(e)),
                    "SegmentTemplate" => current_template = Some(parse_segment_template_attrs(e)),
                    "SegmentList" => current_list = Some(SegmentListRaw::default()),
                    "SegmentBase" => current_seg_base = Some(parse_segment_base_attrs(e)),
                    "S" => {
                        if let (Some(tmpl), Some(entry)) =
                            (current_template.as_mut(), parse_timeline_s(e))
                        {
                            tmpl.timeline.push(entry);
                        }
                    }
                    "Initialization" => {
                        if let Some(sb) = current_seg_base.as_mut() {
                            sb.init_range = xml_attr(e, "range").and_then(|r| parse_byte_range_attr(&r));
                            sb.init_source_url = xml_attr(e, "sourceURL");
                        } else if let Some(list) = current_list.as_mut() {
                            list.init_url = xml_attr(e, "sourceURL");
                        }
                    }
                    "SegmentURL" => {
                        if let (Some(list), Some(m)) = (current_list.as_mut(), xml_attr(e, "media")) {
                            list.segments.push(m);
                        }
                    }
                    _ => {}
                }
            }
            Event::Empty(ref e) => {
                let tag = local_name(e.name().as_ref());
                match tag.as_str() {
                    "ContentProtection" => {
                        if let Some(drm) = classify_drm_scheme(e) {
                            record_drm(&mut all_drm, &drm);
                            if let Some(rep) = current_rep.as_mut() {
                                record_drm(&mut rep.drm_systems, &drm);
                            } else {
                                record_drm(&mut adapt_drm, &drm);
                            }
                        }
                    }
                    "Representation" => adapt_reps.push(parse_rep_attrs(e)),
                    "SegmentTemplate" => {
                        let tmpl = parse_segment_template_attrs(e);
                        if let Some(rep) = current_rep.as_mut() {
                            rep.template = Some(tmpl);
                        } else {
                            adapt_template = Some(tmpl);
                        }
                    }
                    "SegmentBase" => {
                        let sb = parse_segment_base_attrs(e);
                        if let Some(rep) = current_rep.as_mut() {
                            rep.seg_base = Some(sb);
                        } else {
                            adapt_seg_base = Some(sb);
                        }
                    }
                    "S" => {
                        if let (Some(tmpl), Some(entry)) =
                            (current_template.as_mut(), parse_timeline_s(e))
                        {
                            tmpl.timeline.push(entry);
                        }
                    }
                    "Initialization" => {
                        if let Some(sb) = current_seg_base.as_mut() {
                            sb.init_range = xml_attr(e, "range").and_then(|r| parse_byte_range_attr(&r));
                            sb.init_source_url = xml_attr(e, "sourceURL");
                        } else if let Some(list) = current_list.as_mut() {
                            list.init_url = xml_attr(e, "sourceURL");
                        }
                    }
                    "SegmentURL" => {
                        if let (Some(list), Some(m)) = (current_list.as_mut(), xml_attr(e, "media")) {
                            list.segments.push(m);
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(e) => {
                if reading_base_url {
                    let val = e.unescape().unwrap_or_default().trim().to_string();
                    if !val.is_empty() {
                        let parent = scope_stack.iter().rev().nth(1).map(String::as_str).unwrap_or("");
                        match parent {
                            "Representation" => {
                                if let Some(rep) = current_rep.as_mut() {
                                    rep.base_url = Some(val);
                                }
                            }
                            "AdaptationSet" => adapt_base_url = Some(val),
                            "Period" => period_base_url = Some(val),
                            "MPD" => mpd_base_url = Some(val),
                            _ => {}
                        }
                    }
                }
            }
            Event::End(ref e) => {
                let tag = local_name(e.name().as_ref());
                match tag.as_str() {
                    "BaseURL" => reading_base_url = false,
                    "SegmentTemplate" => {
                        if let Some(tmpl) = current_template.take() {
                            if let Some(rep) = current_rep.as_mut() {
                                rep.template = Some(tmpl);
                            } else {
                                adapt_template = Some(tmpl);
                            }
                        }
                    }
                    "SegmentList" => {
                        if let Some(list) = current_list.take() {
                            if let Some(rep) = current_rep.as_mut() {
                                rep.list = Some(list);
                            }
                        }
                    }
                    "SegmentBase" => {
                        if let Some(sb) = current_seg_base.take() {
                            if let Some(rep) = current_rep.as_mut() {
                                rep.seg_base = Some(sb);
                            } else {
                                adapt_seg_base = Some(sb);
                            }
                        }
                    }
                    "Representation" => {
                        if let Some(rep) = current_rep.take() {
                            adapt_reps.push(rep);
                        }
                    }
                    "AdaptationSet" => {
                        for rep in adapt_reps.drain(..) {
                            let effective_base = resolve_base_chain(
                                &root_base,
                                &[
                                    mpd_base_url.as_deref(),
                                    period_base_url.as_deref(),
                                    adapt_base_url.as_deref(),
                                    rep.base_url.as_deref(),
                                ],
                            )?;
                            let mime = rep.mime_type.or_else(|| adapt_mime.clone()).unwrap_or_default();
                            let codecs = rep.codecs.or_else(|| adapt_codecs.clone());
                            let kind = classify_track(&mime, adapt_content_type.as_deref(), codecs.as_deref());
                            let is_drm = !adapt_drm.is_empty() || !rep.drm_systems.is_empty();

                            let (init_url, segment_urls, segment_base) = if let Some(tmpl) =
                                rep.template.or_else(|| adapt_template.clone())
                            {
                                let (i, s) = expand_segment_template(
                                    &tmpl,
                                    &rep.id,
                                    rep.bandwidth,
                                    duration_secs,
                                    &effective_base,
                                )?;
                                (i, s, None)
                            } else if let Some(list) = rep.list {
                                let init = match list.init_url {
                                    Some(u) => Some(effective_base.join(&u)?.to_string()),
                                    None => None,
                                };
                                let mut segs = Vec::with_capacity(list.segments.len());
                                for s in list.segments {
                                    segs.push(effective_base.join(&s)?.to_string());
                                }
                                (init, segs, None)
                            } else if let Some(sb) = rep.seg_base.or_else(|| adapt_seg_base.clone())
                            {
                                let init_u = match sb.init_source_url {
                                    Some(u) => Some(effective_base.join(&u)?.to_string()),
                                    None => None,
                                };
                                (
                                    init_u,
                                    vec![effective_base.to_string()],
                                    Some(DashSegmentBase {
                                        base_url: effective_base.to_string(),
                                        init_range: sb.init_range,
                                        index_range: sb.index_range,
                                    }),
                                )
                            } else {
                                (None, vec![effective_base.to_string()], None)
                            };

                            tracks.push(DashTrack {
                                id: rep.id,
                                kind,
                                mime_type: mime,
                                codecs,
                                bandwidth: rep.bandwidth,
                                width: rep.width,
                                height: rep.height,
                                frame_rate: rep.frame_rate,
                                language: adapt_lang.clone(),
                                init_url,
                                segment_urls,
                                segment_base,
                                is_drm_protected: is_drm,
                            });
                        }
                    }
                    "Period" => period_base_url = None,
                    _ => {}
                }
                scope_stack.pop();
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    if tracks.is_empty() {
        return Err(DashError::Invalid("no representations found in MPD".into()));
    }
    let is_drm_protected = !all_drm.is_empty() || tracks.iter().any(|t| t.is_drm_protected);
    Ok(DashManifest {
        media_presentation_duration_secs: duration_secs,
        tracks,
        is_drm_protected,
        drm_systems: all_drm,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dash_segment_template_and_timeline() {
        let mpd = r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD mediaPresentationDuration="PT12S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="init_$RepresentationID$.mp4" media="chunk_$RepresentationID$_$Number%03d$.m4s" startNumber="1">
        <SegmentTimeline>
          <S t="0" d="4000" r="2"/>
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v720" bandwidth="2500000" width="1280" height="720" codecs="avc1.64001f"/>
      <Representation id="v1080" bandwidth="5000000" width="1920" height="1080" codecs="avc1.640028"/>
    </AdaptationSet>
    <AdaptationSet mimeType="audio/mp4" contentType="audio" lang="en">
      <SegmentTemplate timescale="1000" duration="4000" initialization="init_$RepresentationID$.mp4" media="chunk_$RepresentationID$_$Time$.m4s" startNumber="1"/>
      <Representation id="a128" bandwidth="128000" codecs="mp4a.40.2"/>
    </AdaptationSet>
    <AdaptationSet mimeType="text/vtt" contentType="text" lang="zh">
      <Representation id="sub_zh" bandwidth="1000">
        <BaseURL>subs_zh.vtt</BaseURL>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;

        let manifest = parse_mpd(mpd, "https://cdn.example.com/dash/stream.mpd").unwrap();
        assert_eq!(manifest.media_presentation_duration_secs, Some(12.0));
        assert!(!manifest.is_drm_protected);
        let (v, a) = manifest.best_video_and_audio();
        let v = v.unwrap();
        let a = a.unwrap();
        assert_eq!(v.id, "v1080");
        assert_eq!(v.init_url.as_deref(), Some("https://cdn.example.com/dash/init_v1080.mp4"));
        assert_eq!(v.segment_urls.len(), 3);
        assert_eq!(a.language.as_deref(), Some("en"));
        let sub = manifest.tracks.iter().find(|t| t.kind == TrackKind::Subtitle).unwrap();
        assert_eq!(sub.id, "sub_zh");
        assert_eq!(sub.language.as_deref(), Some("zh"));
    }
}
