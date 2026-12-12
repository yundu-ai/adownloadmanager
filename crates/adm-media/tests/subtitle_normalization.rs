use adm_media::subtitles::{
    bilingual_subtitle_filename, merge_bilingual_cues, normalize_subtitle,
    parse_subtitle_cues, sidecar_subtitle_filename, standalone_subtitle_filename,
    SubtitleInputFormat, SubtitleOutputFormat,
};
use std::path::Path;

#[test]
fn converts_bilibili_bcc_json_to_standard_srt_and_vtt() {
    let bcc = r#"{
        "font_size": 0.4,
        "body": [
            {"from": 0.5, "to": 2.75, "content": "大家好，欢迎来到频道"},
            {"from": 3.0, "to": 5.125, "content": "今天介绍多平台字幕"}
        ]
    }"#;

    let srt = normalize_subtitle(bcc, Some("bcc"), SubtitleOutputFormat::Srt).unwrap();
    assert_eq!(srt.extension, "srt");
    assert_eq!(srt.cue_count, 2);
    assert!(!srt.preserved_raw);
    assert_eq!(
        srt.content.trim(),
        "1\n00:00:00,500 --> 00:00:02,750\n大家好，欢迎来到频道\n\n2\n00:00:03,000 --> 00:00:05,125\n今天介绍多平台字幕"
    );

    let vtt = normalize_subtitle(bcc, None, SubtitleOutputFormat::Vtt).unwrap();
    assert_eq!(vtt.extension, "vtt");
    assert!(vtt.content.starts_with("WEBVTT\n\n"));
    assert!(vtt.content.contains("00:00:00.500 --> 00:00:02.750\n大家好，欢迎来到频道"));
}

#[test]
fn converts_youtube_json3_and_deduplicates_rolling_asr_vtt() {
    let json3 = r#"{
        "events": [
            {"tStartMs": 1000, "dDurationMs": 2200, "segs": [{"utf8": "Hello "}, {"utf8": "YouTube"}]},
            {"tStartMs": 3200, "dDurationMs": 100, "segs": [{"utf8": "\n"}]},
            {"tStartMs": 3500, "dDurationMs": 2500, "segs": [{"utf8": "Auto translate works"}]}
        ]
    }"#;
    let out = normalize_subtitle(json3, Some("json3"), SubtitleOutputFormat::Srt).unwrap();
    assert_eq!(out.cue_count, 2);
    assert!(out.content.contains("00:00:01,000 --> 00:00:03,200\nHello YouTube"));
    assert!(out.content.contains("00:00:03,500 --> 00:00:06,000\nAuto translate works"));

    // Realistic YouTube rolling ASR VTT with <c> word-level timestamps and repeated lines.
    let rolling_vtt = "\
WEBVTT
Kind: captions
Language: en

00:00:00.000 --> 00:00:02.000 align:start position:0%
hello<00:00:00.500><c> world</c>

00:00:02.000 --> 00:00:02.010 align:start position:0%
hello world
 

00:00:02.010 --> 00:00:04.500 align:start position:0%
hello world
this is<00:00:03.000><c> rolling</c>

00:00:04.500 --> 00:00:06.200 align:start position:0%
this is rolling
final line
";
    let clean = normalize_subtitle(rolling_vtt, Some("vtt"), SubtitleOutputFormat::Srt).unwrap();
    let cues = parse_subtitle_cues(&clean.content, SubtitleInputFormat::Srt).unwrap();
    let texts: Vec<&str> = cues.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, vec!["hello world", "this is rolling", "final line"]);
    assert!(cues[0].end_ms <= cues[1].start_ms);
    assert!(cues[1].end_ms <= cues[2].start_ms);
}

#[test]
fn converts_ttml_dfxp_and_preserves_ass_styling_by_default() {
    let ttml = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xmlns="http://www.w3.org/ns/ttml">
  <body>
    <div>
      <p begin="00:00:01.200" end="00:00:03.400">Line one<br/>Line two &amp; more</p>
      <p begin="4.5s" dur="2s">Second cue</p>
    </div>
  </body>
</tt>"#;

    let srt = normalize_subtitle(ttml, Some("ttml"), SubtitleOutputFormat::Srt).unwrap();
    assert_eq!(srt.cue_count, 2);
    assert!(srt.content.contains("00:00:01,200 --> 00:00:03,400\nLine one\nLine two & more"));
    assert!(srt.content.contains("00:00:04,500 --> 00:00:06,500\nSecond cue"));

    let ass = "\
[Script Info]
Title: Styled Anime
ScriptType: v4.00+

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:01.00,0:00:04.00,Default,,0,0,0,,{\\pos(320,240)}Styled text
";
    let preserved = normalize_subtitle(ass, Some("ass"), SubtitleOutputFormat::Srt).unwrap();
    assert!(preserved.preserved_raw);
    assert_eq!(preserved.extension, "ass");
    assert_eq!(preserved.content, ass);
}

#[test]
fn preserves_raw_output_when_requested_and_merges_bilingual_timelines() {
    let bcc = r#"{"body":[{"from":1.0,"to":3.0,"content":"你好"}]}"#;
    let raw = normalize_subtitle(bcc, Some("bcc"), SubtitleOutputFormat::Raw).unwrap();
    assert!(raw.preserved_raw);
    assert_eq!(raw.extension, "json");
    assert_eq!(raw.content, bcc);

    let zh_srt = "1\n00:00:01,000 --> 00:00:03,000\n你好世界\n\n2\n00:00:04,000 --> 00:00:06,000\n再见\n";
    let en_srt = "1\n00:00:01,100 --> 00:00:02,900\nHello world\n\n2\n00:00:07,000 --> 00:00:09,000\nExtra line\n";
    let primary = parse_subtitle_cues(zh_srt, SubtitleInputFormat::Srt).unwrap();
    let secondary = parse_subtitle_cues(en_srt, SubtitleInputFormat::Srt).unwrap();

    let merged = merge_bilingual_cues(&primary, &secondary);
    assert_eq!(merged.len(), 3);
    assert_eq!(merged[0].text, "你好世界\nHello world");
    assert_eq!(merged[1].text, "再见");
    assert_eq!(merged[2].text, "Extra line");
}

#[test]
fn formats_standalone_sidecar_and_bilingual_filenames() {
    assert_eq!(
        standalone_subtitle_filename("My: Cool/Video?", "zh-Hans", "srt"),
        "My_ Cool_Video_.zh-Hans.srt"
    );
    assert_eq!(
        sidecar_subtitle_filename(Path::new("/tmp/videos/demo.mp4"), "en", "vtt"),
        Path::new("/tmp/videos/demo.en.vtt")
    );
    assert_eq!(
        bilingual_subtitle_filename("demo", "zh-Hans", "en", "srt"),
        "demo.zh-Hans-en.srt"
    );
}
