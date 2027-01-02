use quick_xml::events::BytesStart;
use url::Url;

use super::sidx::parse_byte_range_attr;
use super::template::{SegmentTemplateRaw, TimelineEntry};
use super::{DashError, RepRaw, SegmentBaseRaw, TrackKind};

pub(super) fn parse_rep_attrs(e: &BytesStart<'_>) -> RepRaw {
    RepRaw {
        id: xml_attr(e, "id").unwrap_or_default(),
        mime_type: xml_attr(e, "mimeType"),
        codecs: xml_attr(e, "codecs"),
        bandwidth: xml_attr(e, "bandwidth")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        width: xml_attr(e, "width").and_then(|v| v.parse().ok()),
        height: xml_attr(e, "height").and_then(|v| v.parse().ok()),
        frame_rate: xml_attr(e, "frameRate"),
        ..Default::default()
    }
}

pub(super) fn parse_segment_base_attrs(e: &BytesStart<'_>) -> SegmentBaseRaw {
    SegmentBaseRaw {
        index_range: xml_attr(e, "indexRange").and_then(|r| parse_byte_range_attr(&r)),
        init_range: None,
        init_source_url: None,
    }
}

pub(super) fn classify_drm_scheme(e: &BytesStart<'_>) -> Option<String> {
    let uri = xml_attr(e, "schemeIdUri")?.to_ascii_lowercase();
    if uri.contains("edef8ba9-79d6-4ace-a3c8-27dcd51d21ed") {
        Some("Widevine".into())
    } else if uri.contains("9a04f079-9840-4286-ab92-e65be0885f95") {
        Some("PlayReady".into())
    } else if uri.contains("94ce86fb-07ff-4f43-adb8-93d2fa968ca2") {
        Some("FairPlay".into())
    } else if uri.contains("mp4protection") {
        let val = xml_attr(e, "value")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if val == "cenc" || val == "cbcs" || val == "cbc1" || val == "cens" {
            Some(format!("CENC ({val})"))
        } else {
            None
        }
    } else {
        None
    }
}

pub(super) fn record_drm(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|existing| existing == name) {
        list.push(name.to_string());
    }
}

pub(super) fn resolve_base_chain(root: &Url, chain: &[Option<&str>]) -> Result<Url, DashError> {
    let mut cur = root.clone();
    for item in chain.iter().flatten() {
        cur = cur.join(item)?;
    }
    Ok(cur)
}

pub(super) fn parse_segment_template_attrs(e: &BytesStart<'_>) -> SegmentTemplateRaw {
    SegmentTemplateRaw {
        initialization: xml_attr(e, "initialization"),
        media: xml_attr(e, "media"),
        timescale: xml_attr(e, "timescale")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1),
        duration: xml_attr(e, "duration").and_then(|v| v.parse().ok()),
        start_number: xml_attr(e, "startNumber")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1),
        timeline: Vec::new(),
    }
}

pub(super) fn parse_timeline_s(e: &BytesStart<'_>) -> Option<TimelineEntry> {
    let d = xml_attr(e, "d")?.parse::<u64>().ok()?;
    let t = xml_attr(e, "t").and_then(|v| v.parse::<u64>().ok());
    let r = xml_attr(e, "r")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    Some(TimelineEntry { t, d, r })
}

pub(super) fn classify_track(
    mime: &str,
    content_type: Option<&str>,
    codecs: Option<&str>,
) -> TrackKind {
    let m = mime.to_ascii_lowercase();
    let ct = content_type.unwrap_or("").to_ascii_lowercase();
    let c = codecs.unwrap_or("").to_ascii_lowercase();
    if m.starts_with("video/") || ct == "video" {
        TrackKind::Video
    } else if m.starts_with("audio/") || ct == "audio" {
        TrackKind::Audio
    } else if m.starts_with("text/")
        || m.contains("ttml")
        || m.contains("vtt")
        || ct == "text"
        || ct == "subtitle"
        || c.starts_with("wvtt")
        || c.starts_with("stpp")
    {
        TrackKind::Subtitle
    } else {
        TrackKind::Other
    }
}

pub(super) fn local_name(raw: &str) -> String {
    raw.rsplit(':').next().unwrap_or(raw).to_string()
}

pub(super) fn xml_attr(e: &BytesStart<'_>, name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name(attr.key.as_ref()) == name {
            return attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned());
        }
    }
    None
}
