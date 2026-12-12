import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const subs = require("./subtitle_sniffer.js");

describe("ADM Subtitle Sniffer (Ticket 02)", () => {
  it("classifies standalone subtitle responses by MIME, extension, and body magic", () => {
    assert.deepEqual(
      subs.classifySubtitleResponse("https://cdn.site.test/sub/en.vtt?sig=1", "text/vtt; charset=utf-8", ""),
      { formatHint: "vtt" }
    );
    assert.deepEqual(
      subs.classifySubtitleResponse("https://cdn.site.test/sub/zh.srt", "application/octet-stream", ""),
      { formatHint: "srt" }
    );
    assert.deepEqual(
      subs.classifySubtitleResponse("https://cdn.site.test/sub/ep1.ass", "text/plain", "[Script Info]\nDialogue: 0"),
      { formatHint: "ass" }
    );
    assert.deepEqual(
      subs.classifySubtitleResponse("https://cdn.site.test/cap", "application/ttml+xml", "<tt></tt>"),
      { formatHint: "ttml" }
    );
    assert.equal(
      subs.classifySubtitleResponse("https://cdn.site.test/video.mp4", "video/mp4", ""),
      null
    );
  });

  it("extracts DOM <track> subtitles and declarative generic Site Rule subtitles", () => {
    const domTracks = subs.extractDomTrackSubtitles(
      [
        { src: "/subs/zh.vtt", srclang: "zh-Hans", label: "简体中文", kind: "subtitles", default: true },
        { src: "/subs/chapters.vtt", srclang: "en", label: "Chapters", kind: "chapters", default: false },
      ],
      "https://video.example.com/watch/1"
    );
    assert.equal(domTracks.length, 1);
    assert.equal(domTracks[0].url, "https://video.example.com/subs/zh.vtt");
    assert.equal(domTracks[0].language, "zh-Hans");
    assert.equal(domTracks[0].is_default, true);

    const rule = {
      id: "generic_sub",
      enabled: true,
      subtitle_protocol: "generic",
      subtitle_url_patterns: ["/api/video/meta"],
      subtitle_json_paths: ["data.captions.*.url"],
      subtitle_regexes: ['https://cdn\\.example\\.com/[^"]+\\.srt'],
    };
    const payload = JSON.stringify({
      data: {
        captions: [{ url: "https://cdn.example.com/tracks/en.vtt", lang: "en" }],
        extra: "https://cdn.example.com/tracks/ja.srt",
      },
    });
    const res = subs.extractSubtitlesFromSiteRule(
      rule,
      "https://video.example.com/api/video/meta?id=9",
      payload,
      {}
    );
    assert.equal(res.tracks.length, 2);
    assert.equal(res.tracks[0].url, "https://cdn.example.com/tracks/en.vtt");
    assert.equal(res.tracks[1].url, "https://cdn.example.com/tracks/ja.srt");
  });

  it("parses YouTube playerCaptionsTracklistRenderer and builds pot-preserving auto-translate URLs", () => {
    const ytRule = {
      id: "youtube_subtitles",
      enabled: true,
      subtitle_protocol: "youtube_timedtext",
      subtitle_url_patterns: ["/youtubei/v1/player"],
      subtitle_json_paths: ["captions.playerCaptionsTracklistRenderer"],
      subtitle_regexes: [],
    };
    const playerResponse = JSON.stringify({
      captions: {
        playerCaptionsTracklistRenderer: {
          captionTracks: [
            {
              baseUrl: "https://www.youtube.com/api/timedtext?v=abc123&lang=en&expire=999999&signature=SIG1",
              name: { simpleText: "English" },
              vssId: ".en",
              languageCode: "en",
              isTranslatable: true,
            },
            {
              baseUrl: "https://www.youtube.com/api/timedtext?v=abc123&lang=en&kind=asr&expire=999999&signature=SIG2",
              name: { runs: [{ text: "English (auto-generated)" }] },
              vssId: "a.en",
              languageCode: "en",
              kind: "asr",
              isTranslatable: true,
            },
          ],
          translationLanguages: [
            { languageCode: "zh-Hans", languageName: { simpleText: "Chinese (Simplified)" } },
            { languageCode: "ja", languageName: { simpleText: "Japanese" } },
          ],
        },
      },
    });

    const liveCtx = subs.captureTimedtextContext(
      "https://www.youtube.com/api/timedtext?v=abc123&lang=en&pot=LIVE_POT_TOKEN&xorb=2&fmt=json3"
    );
    assert.equal(liveCtx.pot, "LIVE_POT_TOKEN");

    const extracted = subs.extractSubtitlesFromSiteRule(
      ytRule,
      "https://www.youtube.com/youtubei/v1/player",
      playerResponse,
      { timedtextContext: liveCtx }
    );
    assert.equal(extracted.tracks.length, 2);
    assert.equal(extracted.tracks[0].source_kind, "manual");
    assert.equal(extracted.tracks[1].source_kind, "auto_generated");
    assert.equal(extracted.translationLanguages.length, 2);
    assert.match(extracted.tracks[0].url, /pot=LIVE_POT_TOKEN/);

    const translated = subs.buildYouTubeTranslatedTrack(
      extracted.tracks[0],
      "zh-Hans",
      "Chinese (Simplified)",
      liveCtx
    );
    assert.equal(translated.source_kind, "auto_translated");
    assert.equal(translated.language, "zh-Hans");
    assert.equal(translated.target_language, "zh-Hans");
    assert.equal(translated.protocol, "youtube_timedtext");
    assert.match(translated.url, /tlang=zh-Hans/);
    assert.match(translated.url, /pot=LIVE_POT_TOKEN/);
    assert.match(translated.url, /fmt=json3/);

    // Different YouTube video ID must NOT inherit a previous video's pot token across SPA navigation.
    const otherVideoUrl = subs.attachTimedtextContext(
      "https://www.youtube.com/api/timedtext?v=other999&lang=en",
      liveCtx,
      "zh-Hans"
    );
    assert.doesNotMatch(otherVideoUrl, /LIVE_POT_TOKEN/);
    assert.match(otherVideoUrl, /tlang=zh-Hans/);

    // Multiple manifest probe subtitle tracks preserve distinct URLs and never collapse on merge.
    const manifestSubs = subs.mapManifestProbeSubtitles({
      manifest_url: "https://cdn.site/master.m3u8",
      subtitle_tracks: [
        { id: "s0", language: "zh", label: "Chinese", is_default: true },
        { id: "s1", language: "en", label: "English", is_default: false },
      ],
    });
    const mergedManifest = subs.mergeAndDeduplicateSubtitles([], manifestSubs, {});
    assert.equal(mergedManifest.length, 2);
    assert.notEqual(mergedManifest[0].url, mergedManifest[1].url);
    assert.equal(mergedManifest[0].source_kind, "manifest");
    assert.equal(mergedManifest[0].language, "zh");
  });

  it("parses Bilibili player/wbi/v2 CC and AI subtitles and replaces tracks on multi-P cid change", () => {
    const biliRule = {
      id: "bilibili_subtitles",
      enabled: true,
      subtitle_protocol: "bilibili_bcc",
      subtitle_url_patterns: ["/x/player/wbi/v2"],
      subtitle_json_paths: ["data.subtitle.subtitles"],
      subtitle_regexes: [],
    };
    const part1 = JSON.stringify({
      code: 0,
      data: {
        cid: 1001,
        bvid: "BV1demo",
        subtitle: {
          subtitles: [
            {
              id: 1,
              lan: "zh-CN",
              lan_doc: "中文（中国）",
              subtitle_url: "//aisubtitle.hdslb.com/bfs/subtitle/p1_zh.json",
              ai_type: 0,
            },
            {
              id: 2,
              lan: "ai-zh",
              lan_doc: "中文（自动生成）",
              subtitle_url: "//aisubtitle.hdslb.com/bfs/subtitle/p1_ai.json",
              ai_type: 1,
            },
          ],
        },
      },
    });
    const part2 = JSON.stringify({
      code: 0,
      data: {
        cid: 1002,
        bvid: "BV1demo",
        subtitle: {
          subtitles: [
            {
              id: 3,
              lan: "ai-en",
              lan_doc: "English (AI)",
              subtitle_url: "https://aisubtitle.hdslb.com/bfs/subtitle/p2_en.json",
              ai_type: 1,
            },
          ],
        },
      },
    });

    const r1 = subs.extractSubtitlesFromSiteRule(
      biliRule,
      "https://api.bilibili.com/x/player/wbi/v2?bvid=BV1demo&cid=1001",
      part1,
      {}
    );
    assert.equal(r1.tracks.length, 2);
    assert.equal(r1.tracks[0].url, "https://aisubtitle.hdslb.com/bfs/subtitle/p1_zh.json");
    assert.equal(r1.tracks[0].source_kind, "manual");
    assert.equal(r1.tracks[1].source_kind, "auto_generated");
    assert.equal(r1.tracks[1].format_hint, "bcc");

    const r2 = subs.extractSubtitlesFromSiteRule(
      biliRule,
      "https://api.bilibili.com/x/player/wbi/v2?bvid=BV1demo&cid=1002",
      part2,
      {}
    );
    const merged = subs.mergeAndDeduplicateSubtitles(r1.tracks, r2.tracks, {
      replaceProtocol: "bilibili_bcc",
      replaceCid: r2.cid,
    });
    assert.equal(merged.length, 1);
    assert.equal(merged[0].url, "https://aisubtitle.hdslb.com/bfs/subtitle/p2_en.json");
  });
});
