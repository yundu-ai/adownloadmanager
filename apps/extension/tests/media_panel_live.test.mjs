import assert from "node:assert/strict"
import fs from "node:fs"
import { createRequire } from "node:module"
import path from "node:path"
import { describe, it } from "node:test"
import { fileURLToPath } from "node:url"

const require = createRequire(import.meta.url)
const mediaFilter = require("../media/filter.js")
const panelModel = require("../content/panel_model.js")
const rules = require("../media/rules_engine.js")
const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")

describe("ADM Extension Ticket 11: Media Panel Customization, Audio/Subtitles & Live Recording", () => {
  it("classifies customizable media extensions including FLV, TS, audio, subtitles, and '*' wildcard", () => {
    const defaultCfg = mediaFilter.normalizeMediaPanelSettings(null)
    const large = 2 * 1024 * 1024

    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/clip.flv", "video/x-flv", "", defaultCfg, large)?.kind,
      "flv",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/movie.ts", "video/mp2t", "", defaultCfg, large)?.kind,
      "ts",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/song.mp3", "audio/mpeg", "", defaultCfg, large)?.kind,
      "mp3",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/lossless.flac", "audio/flac", "", defaultCfg, large)
        ?.kind,
      "flac",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/track.aac", "audio/aac", "", defaultCfg, large)?.kind,
      "aac",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/podcast.m4a", "audio/mp4", "", defaultCfg, large)?.kind,
      "m4a",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/video.mkv", "video/x-matroska", "", defaultCfg, large)
        ?.kind,
      "mkv",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings(
        "https://cdn.test/subs/en.vtt",
        "text/vtt; charset=utf-8",
        "",
        defaultCfg,
        1200,
      )?.kind,
      "vtt",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/subs/zh.srt", "application/x-subrip", "", defaultCfg, 900)
        ?.kind,
      "srt",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings(
        "https://cdn.test/caption?id=1",
        "text/plain",
        "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\nHi",
        defaultCfg,
        100,
      )?.kind,
      "vtt",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings(
        "https://cdn.test/caption?id=2",
        "text/plain",
        "1\n00:00:01,000 --> 00:00:03,000\nHello",
        defaultCfg,
        100,
      )?.kind,
      "srt",
    )

    // Extended optional formats (ogg, wav, mov, avi) match when enabled
    const extraCfg = mediaFilter.normalizeMediaPanelSettings({
      custom_extensions: ["ogg", "wav", "mov", "avi"],
      min_size_kb: 0,
    })
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/a.ogg", "audio/ogg", "", extraCfg, large)?.kind,
      "ogg",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/a.wav", "audio/wav", "", extraCfg, large)?.kind,
      "wav",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/a.mov", "video/quicktime", "", extraCfg, large)?.kind,
      "mov",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/a.avi", "video/x-msvideo", "", extraCfg, large)?.kind,
      "avi",
    )

    // Custom subset restricts non-manifest files while still detecting HLS/DASH manifests
    const audioSubOnly = mediaFilter.normalizeMediaPanelSettings({
      custom_extensions: ["mp3", "vtt"],
      min_size_kb: 100,
    })
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/clip.mp4", "video/mp4", "", audioSubOnly, large),
      null,
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/clip.flv", "video/x-flv", "", audioSubOnly, large),
      null,
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/track.mp3", "audio/mpeg", "", audioSubOnly, large)?.kind,
      "mp3",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings(
        "https://cdn.test/live.m3u8",
        "application/vnd.apple.mpegurl",
        "",
        audioSubOnly,
        400,
      )?.kind,
      "hls",
    )

    // '*' wildcard captures all media/audio/video/subtitle requests, never HTML/JS/CSS/images
    const wildcardCfg = mediaFilter.normalizeMediaPanelSettings({
      custom_extensions: ["*"],
      min_size_kb: 0,
    })
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/mobile.3gp", "video/3gpp", "", wildcardCfg, large)?.kind,
      "3gp",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/stream", "audio/opus", "", wildcardCfg, large)?.kind,
      "opus",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/page.html", "text/html", "<html>", wildcardCfg, large),
      null,
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings(
        "https://cdn.test/app.js",
        "application/javascript",
        "",
        wildcardCfg,
        large,
      ),
      null,
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/thumb.png", "image/png", "", wildcardCfg, large),
      null,
    )
  })

  it("enforces min_size_kb threshold using Content-Length/Content-Range while sparing manifests and subtitles", () => {
    assert.equal(
      mediaFilter.parseContentLengthFromHeaders([
        { name: "Content-Type", value: "video/mp4" },
        { name: "Content-Length", value: "65536" },
        { name: "Content-Range", value: "bytes 0-65535/10485760" },
      ]),
      10485760,
    )
    assert.equal(
      mediaFilter.parseContentLengthFromHeaders([
        { name: "Content-Range", value: "bytes 0-1023/*" },
        { name: "Content-Length", value: "1024" },
      ]),
      1024,
    )
    assert.equal(mediaFilter.parseContentLengthFromHeaders({ "content-length": "262144" }), 262144)
    assert.equal(mediaFilter.parseContentLengthFromHeaders([]), null)

    const cfg = mediaFilter.normalizeMediaPanelSettings({
      custom_extensions: ["mp4", "mp3", "ts", "srt", "vtt"],
      min_size_kb: 512,
    })

    // Ad bumper < 512 KB is filtered out
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://ads.test/bumper.mp4", "video/mp4", "", cfg, 120 * 1024),
      null,
    )
    // Tiny HLS .ts chunk < 512 KB is filtered out
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/seg01.ts", "video/mp2t", "", cfg, 200 * 1024),
      null,
    )
    // Exact threshold (512 KB) and full video via Content-Range total size pass
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/clip.mp4", "video/mp4", "", cfg, 512 * 1024)?.kind,
      "mp4",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/movie.mp4", "video/mp4", "", cfg, 10 * 1024 * 1024)?.kind,
      "mp4",
    )
    // Unknown size (null) passes
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/stream.mp3", "audio/mpeg", "", cfg, null)?.kind,
      "mp3",
    )
    // Manifests and external subtitles bypass min_size_kb even when tiny
    assert.equal(
      mediaFilter.classifyMediaWithSettings(
        "https://cdn.test/master.m3u8",
        "application/vnd.apple.mpegurl",
        "",
        cfg,
        512,
      )?.kind,
      "hls",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/live.mpd", "application/dash+xml", "", cfg, 1024)?.kind,
      "dash",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/subs.srt", "application/x-subrip", "", cfg, 300)?.kind,
      "srt",
    )
    assert.equal(
      mediaFilter.classifyMediaWithSettings("https://cdn.test/subs.vtt", "text/vtt", "", cfg, 250)?.kind,
      "vtt",
    )
  })

  it("handles per-site panel exclusion, session hide vs permanent domain exclusion", () => {
    const cfg = mediaFilter.normalizeMediaPanelSettings({
      excluded_domains: ["ads.example.com", "*.noisy.net", "https://video.site.org/embeds/*"],
    })

    assert.equal(mediaFilter.isPanelExcludedPage("https://ads.example.com/watch?v=1", cfg), true)
    assert.equal(mediaFilter.isPanelExcludedPage("https://player.noisy.net/frame", cfg), true)
    assert.equal(mediaFilter.isPanelExcludedPage("https://video.site.org/embeds/123", cfg), true)
    assert.equal(mediaFilter.isPanelExcludedPage("https://video.site.org/watch/123", cfg), false)
    assert.equal(mediaFilter.isPanelExcludedPage("https://clean.example.org/watch", cfg), false)

    assert.equal(panelModel.extractHostForExclusion("https://Sub.Example.COM:8443/path"), "sub.example.com")
    assert.equal(panelModel.extractHostForExclusion("about:blank"), null)

    // Session hide suppresses panel without altering excluded_domains
    assert.equal(
      panelModel.shouldShowPanel({
        pageUrl: "https://clean.example.org/watch",
        mediaPanelSettings: cfg,
        hiddenForSession: true,
        hasTargetElement: true,
        mediaCount: 2,
      }),
      false,
    )
    assert.equal(
      panelModel.shouldShowPanel({
        pageUrl: "https://clean.example.org/watch",
        mediaPanelSettings: cfg,
        hiddenForSession: false,
        hasTargetElement: true,
        mediaCount: 2,
      }),
      true,
    )
    assert.equal(
      panelModel.shouldShowPanel({
        pageUrl: "https://ads.example.com/watch",
        mediaPanelSettings: cfg,
        hiddenForSession: false,
        hasTargetElement: true,
        mediaCount: 2,
      }),
      false,
    )
  })

  it("anchors floating bar to both <video> and <audio> players and discovers DOM direct media & tracks", () => {
    const viewport = { width: 1280, height: 720 }
    const mkEl = (tag, rect, extra = {}) => ({
      tagName: tag.toUpperCase(),
      paused: true,
      ended: false,
      readyState: 2,
      getBoundingClientRect: () => rect,
      ...extra,
    })

    // Visible <audio> player alone is anchored when capture_audio_players !== false
    const audioEl = mkEl("audio", { left: 20, top: 100, right: 320, bottom: 148, width: 300, height: 48 })
    assert.equal(panelModel.pickTargetMediaElement([audioEl], viewport, { capture_audio_players: true }), audioEl)
    // Disabled capture_audio_players ignores <audio>
    assert.equal(panelModel.pickTargetMediaElement([audioEl], viewport, { capture_audio_players: false }), null)
    // Actively playing <audio> wins over paused <video>
    const pausedVideo = mkEl(
      "video",
      { left: 0, top: 0, right: 640, bottom: 360, width: 640, height: 360 },
      { paused: true },
    )
    const playingAudio = mkEl(
      "audio",
      { left: 20, top: 400, right: 320, bottom: 448, width: 300, height: 48 },
      { paused: false, readyState: 4 },
    )
    assert.equal(
      panelModel.pickTargetMediaElement([pausedVideo, playingAudio], viewport, { capture_audio_players: true }),
      playingAudio,
    )
    // Fullscreen hides bar
    assert.equal(
      panelModel.pickTargetMediaElement([pausedVideo], viewport, { capture_audio_players: true }, pausedVideo),
      null,
    )
    // Too-small video/audio rejected
    const tinyVideo = mkEl("video", { left: 0, top: 0, right: 100, bottom: 50, width: 100, height: 50 })
    const tinyAudio = mkEl("audio", { left: 0, top: 0, right: 40, bottom: 16, width: 40, height: 16 })
    assert.equal(
      panelModel.pickTargetMediaElement([tinyVideo, tinyAudio], viewport, { capture_audio_players: true }),
      null,
    )

    // Direct DOM <video src>, <audio src>, <source>, <track kind="subtitles"> discovery
    const mockDoc = {
      querySelectorAll(sel) {
        if (sel.includes("video")) {
          return [
            { tagName: "VIDEO", getAttribute: (k) => (k === "src" ? "/media/demo.mp4" : null) },
            { tagName: "VIDEO", getAttribute: (k) => (k === "src" ? "blob:https://site.test/abc" : null) },
          ]
        }
        if (sel.includes("audio")) {
          return [
            { tagName: "SOURCE", getAttribute: (k) => ({ src: "tracks/episode.mp3", type: "audio/mpeg" })[k] || null },
          ]
        }
        if (sel.includes("track")) {
          return [
            {
              tagName: "TRACK",
              getAttribute: (k) =>
                ({ src: "/subs/zh.vtt", kind: "subtitles", label: "中文", srclang: "zh" })[k] || null,
            },
          ]
        }
        return []
      },
    }
    const domItems = panelModel.collectDomMediaElements(
      mockDoc,
      "https://site.test/watch/1",
      "Demo Episode",
      mediaFilter.normalizeMediaPanelSettings(null),
    )
    assert.equal(domItems.length, 3)
    assert.deepEqual(
      domItems.map((i) => ({ url: i.mediaUrl, kind: i.mediaKind })),
      [
        { url: "https://site.test/media/demo.mp4", kind: "mp4" },
        { url: "https://site.test/watch/tracks/episode.mp3", kind: "mp3" },
        { url: "https://site.test/subs/zh.vtt", kind: "vtt" },
      ],
    )
    assert.equal(domItems[2].label, "中文")
  })

  it("detects Live streams, switches between multiple streams, and preserves non-mp4 extensions", () => {
    // Live hints from HLS & DASH manifests
    assert.equal(
      mediaFilter.detectLiveHint(
        "hls",
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:42\n#EXTINF:4.0,\nseg42.ts\n",
      ),
      true,
    )
    assert.equal(
      mediaFilter.detectLiveHint("hls", "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\nseg1.ts\n#EXT-X-ENDLIST\n"),
      false,
    )
    assert.equal(mediaFilter.detectLiveHint("hls", "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2000000\n720p.m3u8\n"), false)
    assert.equal(
      mediaFilter.detectLiveHint("dash", '<?xml version="1.0"?><MPD type="dynamic" minimumUpdatePeriod="PT2S"></MPD>'),
      true,
    )
    assert.equal(mediaFilter.detectLiveHint("dash", '<?xml version="1.0"?><MPD type="static"></MPD>'), false)

    // Live Recording model from probe result
    const liveEntry = {
      mediaUrl: "https://live.example.com/channel/master.m3u8",
      mediaKind: "hls",
      pageTitle: "World News Live",
      isLive: false,
    }
    const liveProbe = {
      manifest_url: liveEntry.mediaUrl,
      suggested_title: "World News Live.mp4",
      is_live: true,
      is_drm_protected: false,
      video_variants: [
        { id: "v1080", label: "1080p · 6.0 Mbps", estimated_bytes: null },
        { id: "v720", label: "720p · 3.0 Mbps", estimated_bytes: null },
      ],
      audio_tracks: [],
      subtitle_tracks: [],
    }
    const liveMenu = panelModel.buildPanelMenuModel(liveProbe, liveEntry)
    assert.equal(liveMenu.isLive, true)
    assert.equal(liveMenu.isStandalone, false)
    assert.ok(liveMenu.liveAction)
    assert.match(liveMenu.liveAction.label, /Record Live|录制直播/i)
    assert.equal(liveMenu.items.length, 2)
    assert.equal(liveMenu.items[0].isLive, true)

    // Popup picker model also propagates isLive
    const popupLiveModel = rules.buildPopupMediaPickerModel(liveProbe, liveEntry)
    assert.equal(popupLiveModel.isLive, true)

    // Standalone files preserve exact extensions; subtitle entries are identified separately from regular files.
    const mp3Entry = {
      mediaUrl: "https://cdn.test/podcast/ep01.mp3?token=1",
      mediaKind: "mp3",
      pageTitle: "Morning Tech Podcast",
      sizeBytes: 4_500_000,
    }
    const srtEntry = {
      mediaUrl: "https://cdn.test/subs/movie.en.srt",
      mediaKind: "srt",
      pageTitle: "Movie Night",
      sizeBytes: 12_400,
    }
    const vttEntry = {
      mediaUrl: "https://cdn.test/subs/zh-CN.vtt",
      mediaKind: "vtt",
      pageTitle: "",
      sizeBytes: 8_200,
    }
    const webmEntry = {
      mediaUrl: "https://cdn.test/clips/clip.webm",
      mediaKind: "webm",
      pageTitle: "Demo Clip",
      sizeBytes: 9_000_000,
    }

    assert.equal(mediaFilter.buildMediaFilename(mp3Entry, mp3Entry.pageTitle), "Morning Tech Podcast.mp3")
    assert.equal(mediaFilter.buildMediaFilename(srtEntry, srtEntry.pageTitle), "Movie Night.srt")
    assert.equal(mediaFilter.buildMediaFilename(vttEntry, vttEntry.pageTitle), "zh-CN.vtt")
    assert.equal(mediaFilter.buildMediaFilename(webmEntry, webmEntry.pageTitle), "Demo Clip.webm")

    const mp3Payload = mediaFilter.buildDownloadActionPayload(mp3Entry, {
      headers: { Referer: "https://site.test/" },
      proxyOverride: null,
    })
    assert.equal(mp3Payload.type, "download_file")
    assert.equal(mp3Payload.url, mp3Entry.mediaUrl)
    assert.equal(mp3Payload.filename, "Morning Tech Podcast.mp3")

    assert.equal(mediaFilter.isSubtitleMediaEntry(srtEntry), true)
    assert.equal(mediaFilter.isSubtitleMediaEntry(vttEntry), true)
    assert.equal(mediaFilter.isSubtitleMediaEntry(mp3Entry), false)
    const srtTrack = mediaFilter.buildSubtitleTrackFromEntry(srtEntry)
    assert.equal(srtTrack.url, srtEntry.mediaUrl)
    assert.equal(srtTrack.format_hint, "srt")
    assert.equal(srtTrack.source_kind, "generic")
    assert.equal(srtTrack.language, "und")
    const srtMenu = panelModel.buildPanelMenuModel(null, srtEntry)
    assert.equal(srtMenu.downloadKind, "subtitle")
    assert.match(srtMenu.items[0].label, /字幕/)

    const hlsPayload = mediaFilter.buildDownloadActionPayload(liveEntry, {
      headers: { Referer: "https://live.example.com/" },
      selection: { video_id: "v1080", audio_id: null, subtitle_id: null, audio_only: false },
      proxyOverride: "http://127.0.0.1:8080",
    })
    assert.equal(hlsPayload.type, "download_media")
    assert.equal(hlsPayload.manifest_url, liveEntry.mediaUrl)
    assert.equal(hlsPayload.filename, "World News Live.mp4")
    assert.equal(hlsPayload.proxy_override, "http://127.0.0.1:8080")

    // Multi-stream selector lists every detected item (live stream + audio + subtitle)
    const selectorItems = panelModel.buildStreamSelectorItems([mp3Entry, srtEntry, { ...liveEntry, isLive: true }])
    assert.equal(selectorItems.length, 3)
    assert.equal(selectorItems[0].mediaUrl, liveEntry.mediaUrl)
    assert.equal(selectorItems[0].isLive, true)
    assert.equal(selectorItems[1].mediaKind, "mp3")
    assert.equal(selectorItems[2].mediaKind, "srt")
    assert.equal(selectorItems[2].category, "subtitle")
    assert.match(selectorItems[2].shortLabel, /字幕/)
  })

  it("registers media/filter.js and content/panel_model.js across Chromium, Firefox, Popup, and build.mjs", () => {
    const chromeMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.json"), "utf8"))
    const ffMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.firefox.json"), "utf8"))
    const buildSrc = fs.readFileSync(path.join(extDir, "build.mjs"), "utf8")
    const popupHtml = fs.readFileSync(path.join(extDir, "ui", "popup.html"), "utf8")

    for (const mod of ["media/filter.js", "content/panel_model.js"]) {
      assert.ok(chromeMf.content_scripts[0].js.includes(mod), `manifest.json missing ${mod}`)
      assert.ok(ffMf.content_scripts[0].js.includes(mod), `manifest.firefox.json missing ${mod}`)
      assert.ok(buildSrc.includes(`"${mod}"`), `build.mjs missing ${mod}`)
      assert.ok(popupHtml.includes(mod), `ui/popup.html missing ${mod}`)
    }
    assert.ok(ffMf.background.scripts.includes("media/filter.js"))
    assert.deepEqual(chromeMf.content_scripts[0].js, ffMf.content_scripts[0].js)
  })
})
