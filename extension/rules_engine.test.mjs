import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const rules = require("./rules_engine.js");

describe("ADM Extension Rules Engine (Ticket 14)", () => {
  it("matches exact and wildcard excluded domains accurately", () => {
    const excluded = [
      "*.update.microsoft.com",
      "download.windowsupdate.com",
      "*.example.com",
    ];
    assert.equal(rules.isExcludedDomain("fe2.update.microsoft.com", excluded), true);
    assert.equal(rules.isExcludedDomain("a.b.update.microsoft.com", excluded), true);
    assert.equal(rules.isExcludedDomain("download.windowsupdate.com", excluded), true);
    assert.equal(rules.isExcludedDomain("cdn.example.com", excluded), true);
    assert.equal(rules.isExcludedDomain("example.com", excluded), false);
    assert.equal(rules.isExcludedDomain("evil-example.com", excluded), false);
    assert.equal(rules.isExcludedDomain("update.microsoft.com", excluded), false);
  });

  it("classifies extensionless Media Streams by MIME and response body magic + DRM hints", () => {
    const hlsByMime = rules.classifyMediaResponse(
      "https://stream.example.org/manifest?id=99",
      "application/vnd.apple.mpegurl; charset=utf-8",
      ""
    );
    assert.equal(hlsByMime.kind, "hls");
    assert.equal(hlsByMime.isDrmHint, false);

    const hlsByBodyDrm = rules.classifyMediaResponse(
      "https://stream.example.org/play",
      "text/plain",
      "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,KEYFORMAT=\"com.apple.streamingkeydelivery\"\nseg.ts"
    );
    assert.equal(hlsByBodyDrm.kind, "hls");
    assert.equal(hlsByBodyDrm.isDrmHint, true);

    const dashByBody = rules.classifyMediaResponse(
      "https://stream.example.org/api/get_manifest",
      "application/xml",
      '<?xml version="1.0"?><MPD><ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/></MPD>'
    );
    assert.equal(dashByBody.kind, "dash");
    assert.equal(dashByBody.isDrmHint, true);

    assert.equal(rules.classifyMediaResponse("https://site.test/page.html", "text/html", "<html>"), null);
    assert.equal(rules.classifyMediaResponse("https://cdn.test/seg01.ts", "video/mp2t", ""), null);
  });

  it("extracts media URLs from declarative JSON Site Rules", () => {
    const siteRules = [
      {
        id: "demo",
        name: "Demo",
        host_patterns: ["*.video.example.net"],
        response_url_patterns: ["/api/playinfo"],
        media_json_paths: ["data.streams.*.hls_url", "data.dash_url"],
        media_regexes: ['https://cdn\\.video\\.example\\.net/[^"]+\\.mp4'],
        enabled: true,
      },
    ];
    const matched = rules.matchSiteRulesForHost("watch.video.example.net", siteRules);
    assert.equal(matched.length, 1);

    const apiJson = JSON.stringify({
      data: {
        dash_url: "https://cdn.video.example.net/v1/manifest.mpd?sig=1",
        streams: [
          { hls_url: "https://cdn.video.example.net/v1/1080p.m3u8" },
          { hls_url: "https://cdn.video.example.net/v1/720p.m3u8" },
        ],
        fallback: "https://cdn.video.example.net/v1/raw.mp4",
      },
    });
    const extracted = rules.extractMediaFromSiteRule(
      matched[0],
      "https://watch.video.example.net/api/playinfo?vid=42",
      apiJson
    );
    assert.equal(extracted.length, 4);
    assert.equal(extracted[0].mediaKind, "hls");
    assert.equal(extracted[2].mediaKind, "dash");
    assert.equal(extracted[3].mediaKind, "mp4");
  });

  it("builds Shadow DOM variant menu items and flags DRM protected streams", () => {
    const normalModel = rules.buildVariantMenuModel(
      {
        manifest_url: "https://cdn.example/stream.mpd",
        suggested_title: "Lecture.mp4",
        is_drm_protected: false,
        video_variants: [
          { id: "v1080", label: "1080p · 5.0 Mbps [avc1]", estimated_bytes: 50 * 1024 * 1024 },
          { id: "v720", label: "720p · 2.0 Mbps [avc1]", estimated_bytes: 20 * 1024 * 1024 },
        ],
        audio_tracks: [{ id: "a_en", label: "en — 128 kbps [mp4a]" }],
      },
      null
    );
    assert.equal(normalModel.drmProtected, false);
    assert.equal(normalModel.items.length, 3);
    assert.match(normalModel.items[0].label, /1080p.*50\.0 MB/);
    assert.deepEqual(normalModel.items[0].selection, {
      video_id: "v1080",
      audio_id: "a_en",
      subtitle_id: null,
      audio_only: false,
    });
    assert.equal(normalModel.items[2].selection.audio_only, true);

    const drmModel = rules.buildVariantMenuModel(
      {
        manifest_url: "https://cdn.example/drm.mpd",
        is_drm_protected: true,
        drm_message: "受 DRM 保护 (Widevine)，无法下载",
        video_variants: [{ id: "v1", label: "1080p" }],
      },
      null
    );
    assert.equal(drmModel.drmProtected, true);
    assert.equal(drmModel.items.length, 0);
    assert.match(drmModel.drmMessage, /DRM/);
  });

  it("applies real-time ConfigUpdated envelopes cleanly", () => {
    const state = {
      captureExtensions: new Set(["zip"]),
      excludedDomains: [],
      siteRules: [],
      mediaAutoBestQuality: false,
    };
    rules.applyConfigUpdate(state, {
      type: "config_updated",
      capture_extensions: [".MP4", "mkv", "flac"],
      excluded_domains: ["*.corp.local"],
      site_rules: [{ id: "r1", name: "R1", host_patterns: ["*.x.io"], enabled: true }],
      media_auto_best_quality: true,
    });
    assert.equal(state.captureExtensions.has("mp4"), true);
    assert.equal(state.captureExtensions.has("flac"), true);
    assert.equal(rules.isExcludedDomain("app.corp.local", state.excludedDomains), true);
    assert.equal(state.siteRules.length, 1);
    assert.equal(state.mediaAutoBestQuality, true);
  });
});
