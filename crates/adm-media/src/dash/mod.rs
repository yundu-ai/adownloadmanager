mod template;

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

pub use template::parse_iso8601_duration;
use template::{expand_segment_template, SegmentTemplateRaw, TimelineEntry};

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
pub enum TrackKind {
    Video,
    Audio,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashManifest {
    pub media_presentation_duration_secs: Option<f64>,
    pub tracks: Vec<DashTrack>,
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
pub struct DashTrack {
    pub id: String,
    pub kind: TrackKind,
    pub mime_type: String,
    pub codecs: Option<String>,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub init_url: Option<String>,
    pub segment_urls: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct SegmentListRaw {
    init_url: Option<String>,
    segments: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct RepRaw {
    id: String,
    mime_type: Option<String>,
    codecs: Option<String>,
    bandwidth: u64,
    width: Option<u32>,
    height: Option<u32>,
    base_url: Option<String>,
    template: Option<SegmentTemplateRaw>,
    list: Option<SegmentListRaw>,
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
    let mut adapt_template: Option<SegmentTemplateRaw> = None;
    let mut adapt_reps: Vec<RepRaw> = Vec::new();

    let mut current_rep: Option<RepRaw> = None;
    let mut current_template: Option<SegmentTemplateRaw> = None;
    let mut current_list: Option<SegmentListRaw> = None;

    let mut scope_stack: Vec<String> = Vec::new();
    let mut reading_base_url = false;
    let mut tracks: Vec<DashTrack> = Vec::new();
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
                        adapt_base_url = None;
                        adapt_template = None;
                        adapt_reps.clear();
                    }
                    "Representation" => current_rep = Some(parse_rep_attrs(e)),
                    "SegmentTemplate" => current_template = Some(parse_segment_template_attrs(e)),
                    "SegmentList" => current_list = Some(SegmentListRaw::default()),
                    "S" => {
                        if let (Some(tmpl), Some(entry)) =
                            (current_template.as_mut(), parse_timeline_s(e))
                        {
                            tmpl.timeline.push(entry);
                        }
                    }
                    "Initialization" => {
                        if let Some(list) = current_list.as_mut() {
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
                    "Representation" => adapt_reps.push(parse_rep_attrs(e)),
                    "SegmentTemplate" => {
                        let tmpl = parse_segment_template_attrs(e);
                        if let Some(rep) = current_rep.as_mut() {
                            rep.template = Some(tmpl);
                        } else {
                            adapt_template = Some(tmpl);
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
                        if let Some(list) = current_list.as_mut() {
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
                            let kind = classify_track(&mime, adapt_content_type.as_deref());

                            let (init_url, segment_urls) = if let Some(tmpl) =
                                rep.template.or_else(|| adapt_template.clone())
                            {
                                expand_segment_template(
                                    &tmpl,
                                    &rep.id,
                                    rep.bandwidth,
                                    duration_secs,
                                    &effective_base,
                                )?
                            } else if let Some(list) = rep.list {
                                let init = match list.init_url {
                                    Some(u) => Some(effective_base.join(&u)?.to_string()),
                                    None => None,
                                };
                                let mut segs = Vec::with_capacity(list.segments.len());
                                for s in list.segments {
                                    segs.push(effective_base.join(&s)?.to_string());
                                }
                                (init, segs)
                            } else {
                                (None, vec![effective_base.to_string()])
                            };

                            tracks.push(DashTrack {
                                id: rep.id,
                                kind,
                                mime_type: mime,
                                codecs,
                                bandwidth: rep.bandwidth,
                                width: rep.width,
                                height: rep.height,
                                init_url,
                                segment_urls,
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
    Ok(DashManifest {
        media_presentation_duration_secs: duration_secs,
        tracks,
    })
}

fn parse_rep_attrs(e: &quick_xml::events::BytesStart<'_>) -> RepRaw {
    RepRaw {
        id: xml_attr(e, "id").unwrap_or_default(),
        mime_type: xml_attr(e, "mimeType"),
        codecs: xml_attr(e, "codecs"),
        bandwidth: xml_attr(e, "bandwidth").and_then(|v| v.parse().ok()).unwrap_or(0),
        width: xml_attr(e, "width").and_then(|v| v.parse().ok()),
        height: xml_attr(e, "height").and_then(|v| v.parse().ok()),
        ..Default::default()
    }
}

fn resolve_base_chain(root: &Url, chain: &[Option<&str>]) -> Result<Url, DashError> {
    let mut cur = root.clone();
    for item in chain.iter().flatten() {
        cur = cur.join(item)?;
    }
    Ok(cur)
}

fn parse_segment_template_attrs(e: &quick_xml::events::BytesStart<'_>) -> SegmentTemplateRaw {
    SegmentTemplateRaw {
        initialization: xml_attr(e, "initialization"),
        media: xml_attr(e, "media"),
        timescale: xml_attr(e, "timescale").and_then(|v| v.parse().ok()).unwrap_or(1),
        duration: xml_attr(e, "duration").and_then(|v| v.parse().ok()),
        start_number: xml_attr(e, "startNumber").and_then(|v| v.parse().ok()).unwrap_or(1),
        timeline: Vec::new(),
    }
}

fn parse_timeline_s(e: &quick_xml::events::BytesStart<'_>) -> Option<TimelineEntry> {
    let d = xml_attr(e, "d")?.parse::<u64>().ok()?;
    let t = xml_attr(e, "t").and_then(|v| v.parse::<u64>().ok());
    let r = xml_attr(e, "r").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    Some(TimelineEntry { t, d, r })
}

fn classify_track(mime: &str, content_type: Option<&str>) -> TrackKind {
    let m = mime.to_ascii_lowercase();
    let ct = content_type.unwrap_or("").to_ascii_lowercase();
    if m.starts_with("video/") || ct == "video" {
        TrackKind::Video
    } else if m.starts_with("audio/") || ct == "audio" {
        TrackKind::Audio
    } else {
        TrackKind::Other
    }
}

fn local_name(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    s.rsplit(':').next().unwrap_or(&s).to_string()
}

fn xml_attr(e: &quick_xml::events::BytesStart<'_>, name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name(attr.key.as_ref()) == name {
            return attr.unescape_value().ok().map(|v| v.into_owned());
        }
    }
    None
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
    <AdaptationSet mimeType="audio/mp4" contentType="audio">
      <SegmentTemplate timescale="1000" duration="4000" initialization="init_$RepresentationID$.mp4" media="chunk_$RepresentationID$_$Time$.m4s" startNumber="1"/>
      <Representation id="a128" bandwidth="128000" codecs="mp4a.40.2"/>
    </AdaptationSet>
  </Period>
</MPD>"#;

        let manifest = parse_mpd(mpd, "https://cdn.example.com/dash/stream.mpd").unwrap();
        assert_eq!(manifest.media_presentation_duration_secs, Some(12.0));
        let (v, a) = manifest.best_video_and_audio();
        let v = v.unwrap();
        let a = a.unwrap();
        assert_eq!(v.id, "v1080");
        assert_eq!(v.init_url.as_deref(), Some("https://cdn.example.com/dash/init_v1080.mp4"));
        assert_eq!(v.segment_urls.len(), 3);
        assert_eq!(v.segment_urls[0], "https://cdn.example.com/dash/chunk_v1080_001.m4s");
        assert_eq!(v.segment_urls[2], "https://cdn.example.com/dash/chunk_v1080_003.m4s");
        assert_eq!(a.id, "a128");
        assert_eq!(a.segment_urls[1], "https://cdn.example.com/dash/chunk_a128_4000.m4s");
    }
}
