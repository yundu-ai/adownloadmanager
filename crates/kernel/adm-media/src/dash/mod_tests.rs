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
    assert!(!manifest.is_dynamic);
    assert!(manifest.minimum_update_period_secs.is_none());
    assert!(!manifest.is_drm_protected);
    let (v, a) = manifest.best_video_and_audio();
    let v = v.unwrap();
    let a = a.unwrap();
    assert_eq!(v.id, "v1080");
    assert_eq!(
        v.init_url.as_deref(),
        Some("https://cdn.example.com/dash/init_v1080.mp4")
    );
    assert_eq!(v.segment_urls.len(), 3);
    assert_eq!(v.segment_durations_secs, vec![4.0, 4.0, 4.0]);
    assert_eq!(a.language.as_deref(), Some("en"));
    let sub = manifest
        .tracks
        .iter()
        .find(|t| t.kind == TrackKind::Subtitle)
        .unwrap();
    assert_eq!(sub.id, "sub_zh");
    assert_eq!(sub.language.as_deref(), Some("zh"));
}

#[test]
fn parses_dynamic_live_dash_mpd_with_minimum_update_period() {
    let mpd = r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD type="dynamic" minimumUpdatePeriod="PT2.5S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="init_v.mp4" media="seg_v_$Number$.m4s" startNumber="10">
        <SegmentTimeline>
          <S t="20000" d="2000" r="1"/>
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v_live" bandwidth="3000000" width="1280" height="720"/>
    </AdaptationSet>
    <AdaptationSet mimeType="audio/mp4" contentType="audio">
      <SegmentList timescale="1000" duration="2000">
        <Initialization sourceURL="init_a.mp4"/>
        <SegmentURL media="seg_a_10.m4s"/>
        <SegmentURL media="seg_a_11.m4s"/>
      </SegmentList>
      <Representation id="a_live" bandwidth="128000"/>
    </AdaptationSet>
  </Period>
</MPD>"#;

    let manifest = parse_mpd(mpd, "https://live.example.com/dash/live.mpd").unwrap();
    assert!(manifest.is_dynamic);
    assert_eq!(manifest.minimum_update_period_secs, Some(2.5));
    assert_eq!(manifest.media_presentation_duration_secs, None);
    let (v, a) = manifest.best_video_and_audio();
    let v = v.unwrap();
    let a = a.unwrap();
    assert_eq!(v.segment_urls.len(), 2);
    assert_eq!(v.segment_durations_secs, vec![2.0, 2.0]);
    assert_eq!(a.segment_urls.len(), 2);
    assert_eq!(a.segment_durations_secs, vec![2.0, 2.0]);
}
