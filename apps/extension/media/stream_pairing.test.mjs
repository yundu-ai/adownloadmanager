import assert from "node:assert/strict"
import fs from "node:fs"
import { createRequire } from "node:module"
import path from "node:path"
import { describe, it } from "node:test"
import { fileURLToPath } from "node:url"

const require = createRequire(import.meta.url)
const pairing = require("./stream_pairing.js")
const mediaFilter = require("./filter.js")
const panelModel = require("../content/panel_model.js")
const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")

describe("ADM Cross-Platform Split Video + Audio Stream Pairing", () => {
  it("classifies and pairs Douyin/TikTok split video + short-video audio even below 512KB or octet-stream", () => {
    const cfg = mediaFilter.normalizeMediaPanelSettings({ min_size_kb: 512 })
    const vUrl =
      "https://v26-web-prime.douyinvod.com/video/tos/cn/tos-cn-vd-0026/ooIIzIAAvAFg4xw9/media-video-avc1/?a=6383&br=2125&mime_type=video_mp4&l=20261212200701ABCD&signature=deadbeef"
    const aUrl =
      "https://v26-web-prime.douyinvod.com/video/tos/cn/tos-cn-vd-0026/ooAudioHash99999/media-audio-und-mp4a/?a=6383&br=128&mime_type=audio_mp4&l=20261212200701ABCD&signature=cafebabe"

    // Audio is 160 KB (< 512 KB min_size_kb) and served as application/octet-stream: must STILL be captured!
    const vClass = pairing.classifySniffedCandidate(vUrl, "video/mp4", "", cfg, 47 * 1024 * 1024, mediaFilter)
    const aClass = pairing.classifySniffedCandidate(aUrl, "application/octet-stream", "", cfg, 160 * 1024, mediaFilter)

    assert.equal(vClass?.kind, "mp4")
    assert.equal(vClass?.trackMeta?.role, "video_only")
    assert.equal(vClass?.trackMeta?.codec, "H.264")
    // Signed Douyin URL must never have query params altered.
    assert.equal(vClass?.mediaUrl, vUrl)

    assert.equal(aClass?.kind, "m4a")
    assert.equal(aClass?.trackMeta?.role, "audio_only")
    assert.equal(aClass?.mediaUrl, aUrl)

    const entries = [
      {
        mediaUrl: vClass.mediaUrl,
        mediaKind: vClass.kind,
        mime: "video/mp4",
        pageUrl: "https://www.douyin.com/video/7400001",
        pageTitle: "抖音测试视频",
        sizeBytes: vClass.sizeBytes,
        trackMeta: vClass.trackMeta,
        detectedAt: 1000,
      },
      {
        mediaUrl: aClass.mediaUrl,
        mediaKind: aClass.kind,
        mime: "application/octet-stream",
        pageUrl: "https://www.douyin.com/video/7400001",
        pageTitle: "抖音测试视频",
        sizeBytes: aClass.sizeBytes,
        trackMeta: aClass.trackMeta,
        detectedAt: 1400,
      },
    ]

    const changed = pairing.pairTabMediaEntries(entries)
    assert.equal(changed.length, 1)
    assert.equal(entries[0].pairedAudioUrl, aUrl)
    assert.equal(entries[0].candidateAudioTracks.length, 1)
    assert.equal(entries[1].pairedAudioUrl, undefined)

    // Payload builds download_media with selection.audio_url and preserves .mp4 extension.
    const payload = mediaFilter.buildDownloadActionPayload(entries[0], {
      headers: { Referer: "https://www.douyin.com" },
      audioHeaders: { Referer: "https://www.douyin.com", Cookie: "a=1" },
    })
    assert.equal(payload.type, "download_media")
    assert.equal(payload.manifest_url, vUrl)
    assert.equal(payload.filename, "抖音测试视频.mp4")
    assert.equal(payload.selection.audio_url, aUrl)
    assert.equal(payload.selection.audio_headers.Cookie, "a=1")

    // Explicit empty audio_url ("Video only") reverts to direct download_file.
    const videoOnlyPayload = mediaFilter.buildDownloadActionPayload(entries[0], {
      selection: { audio_url: "" },
    })
    assert.equal(videoOnlyPayload.type, "download_file")
    assert.equal(videoOnlyPayload.url, vUrl)
  })

  it("pairs Bilibili .m4s streams strictly by cid prefix and converts filename to .mp4", () => {
    const cfg = mediaFilter.normalizeMediaPanelSettings({ min_size_kb: 512 })
    const v1 = "https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/12/34/111111-1-30080.m4s?e=123"
    const a1 = "https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/12/34/111111-1-30280.m4s?e=123"
    const a2 = "https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/56/78/222222-1-30280.m4s?e=123"

    const vc = pairing.classifySniffedCandidate(v1, "application/octet-stream", "", cfg, 12_000_000, mediaFilter)
    const ac1 = pairing.classifySniffedCandidate(a1, "application/octet-stream", "", cfg, 180_000, mediaFilter)
    const ac2 = pairing.classifySniffedCandidate(a2, "application/octet-stream", "", cfg, 250_000, mediaFilter)

    assert.equal(vc?.kind, "mp4")
    assert.equal(vc?.trackMeta?.groupKey, "bili:111111")
    assert.equal(ac1?.kind, "m4a")
    assert.equal(ac1?.trackMeta?.groupKey, "bili:111111")

    const entries = [
      {
        mediaUrl: v1,
        mediaKind: "mp4",
        pageUrl: "https://www.bilibili.com/video/BV1xx",
        pageTitle: "B站测试",
        detectedAt: 2000,
        trackMeta: vc.trackMeta,
      },
      {
        mediaUrl: a2,
        mediaKind: "m4a",
        pageUrl: "https://www.bilibili.com/video/BV1xx",
        pageTitle: "B站测试",
        detectedAt: 2010,
        trackMeta: ac2.trackMeta,
      },
      {
        mediaUrl: a1,
        mediaKind: "m4a",
        pageUrl: "https://www.bilibili.com/video/BV1xx",
        pageTitle: "B站测试",
        detectedAt: 2500,
        trackMeta: ac1.trackMeta,
      },
    ]
    pairing.pairTabMediaEntries(entries)
    // Even though a2 was detected closer in time, a1 shares exact cid prefix `bili:111111`!
    assert.equal(entries[0].pairedAudioUrl, a1)
    assert.equal(mediaFilter.buildMediaFilename({ mediaUrl: v1, mediaKind: "mp4" }, ""), "111111-1-30080.mp4")
  })

  it("normalizes YouTube videoplayback range params and pairs container-matched audio", () => {
    const cfg = mediaFilter.normalizeMediaPanelSettings({ min_size_kb: 512 })
    const rawVideo =
      "https://rr1---sn-abc.googlevideo.com/videoplayback?expire=1799999999&ei=XYZ123&itag=137&mime=video%2Fmp4&clen=45000000&range=0-65535&rn=4&rbuf=1000&sig=abc"
    const rawAudioAac =
      "https://rr1---sn-abc.googlevideo.com/videoplayback?expire=1799999999&ei=XYZ123&itag=140&mime=audio%2Fmp4&clen=350000&range=0-32767&rn=5&rbuf=0&sig=def"
    const rawAudioOpus =
      "https://rr1---sn-abc.googlevideo.com/videoplayback?expire=1799999999&ei=XYZ123&itag=251&mime=audio%2Fwebm&clen=380000&range=0-32767&rn=6&sig=ghi"

    const vc = pairing.classifySniffedCandidate(rawVideo, "video/mp4", "", cfg, null, mediaFilter)
    const acAac = pairing.classifySniffedCandidate(rawAudioAac, "audio/mp4", "", cfg, null, mediaFilter)
    const acOpus = pairing.classifySniffedCandidate(rawAudioOpus, "audio/webm", "", cfg, null, mediaFilter)

    assert.ok(!vc.mediaUrl.includes("range=") && !vc.mediaUrl.includes("rn="))
    assert.ok(vc.mediaUrl.includes("sig=abc") && vc.mediaUrl.includes("ei=XYZ123"))
    assert.equal(vc.sizeBytes, 45_000_000)
    assert.equal(acAac.sizeBytes, 350_000)

    const entries = [
      {
        mediaUrl: vc.mediaUrl,
        mediaKind: vc.kind,
        mime: "video/mp4",
        pageUrl: "https://www.youtube.com/watch?v=1",
        detectedAt: 5000,
        trackMeta: vc.trackMeta,
      },
      {
        mediaUrl: acOpus.mediaUrl,
        mediaKind: acOpus.kind,
        mime: "audio/webm",
        pageUrl: "https://www.youtube.com/watch?v=1",
        detectedAt: 5050,
        trackMeta: acOpus.trackMeta,
      },
      {
        mediaUrl: acAac.mediaUrl,
        mediaKind: acAac.kind,
        mime: "audio/mp4",
        pageUrl: "https://www.youtube.com/watch?v=1",
        detectedAt: 5100,
        trackMeta: acAac.trackMeta,
      },
    ]
    pairing.pairTabMediaEntries(entries)
    // For H.264 MP4 (itag 137), container-compatible AAC M4A (itag 140) ranks above WebM Opus for zero-FFmpeg remux!
    assert.equal(entries[0].pairedAudioUrl, acAac.mediaUrl)
    assert.equal(entries[0].candidateAudioTracks.length, 2)
  })

  it("pairs Reddit v.redd.it and generic unknown MSE websites while isolating different pages", () => {
    const entries = [
      {
        mediaUrl: "https://v.redd.it/abc123/DASH_720.mp4",
        mediaKind: "mp4",
        mime: "video/mp4",
        pageUrl: "https://www.reddit.com/r/rust/comments/abc123/",
        detectedAt: 1000,
      },
      {
        mediaUrl: "https://v.redd.it/abc123/DASH_AUDIO_128.mp4",
        mediaKind: "m4a",
        mime: "audio/mp4",
        pageUrl: "https://www.reddit.com/r/rust/comments/abc123/",
        detectedAt: 1100,
      },
      // Generic unknown site with sibling /video/ and /audio/ folders
      {
        mediaUrl: "https://media.example.org/streams/ep42/video/1080p.mp4",
        mediaKind: "mp4",
        mime: "video/mp4",
        pageUrl: "https://example.org/watch/ep42",
        detectedAt: 2000,
      },
      {
        mediaUrl: "https://media.example.org/streams/ep42/audio/main.m4a",
        mediaKind: "m4a",
        mime: "audio/mp4",
        pageUrl: "https://example.org/watch/ep42",
        detectedAt: 2200,
      },
    ]
    pairing.pairTabMediaEntries(entries)
    assert.equal(entries[0].pairedAudioUrl, "https://v.redd.it/abc123/DASH_AUDIO_128.mp4")
    assert.equal(entries[2].pairedAudioUrl, "https://media.example.org/streams/ep42/audio/main.m4a")

    // Verify floating panel model exposes paired split stream with audio selector + video-only choice.
    const menu = panelModel.buildPanelMenuModel(null, entries[2])
    assert.equal(menu.isPairedSplit, true)
    assert.equal(menu.downloadKind, "media")
    assert.equal(menu.audioTracks.length, 2)
    assert.equal(menu.audioTracks[0].id, "https://media.example.org/streams/ep42/audio/main.m4a")
    assert.equal(menu.audioTracks[1].id, "")
  })

  it("builds offer_download payloads with media_selection and formats all download feedback states", () => {
    const entry = {
      mediaUrl: "https://v26-web-prime.douyinvod.com/video/tos/cn/hashA/media-video-avc1/?a=1",
      mediaKind: "mp4",
      mime: "video/mp4",
      sizeBytes: 48_000_000,
      pageTitle: "抖音演示",
      pairedAudioUrl: "https://v26-web-prime.douyinvod.com/video/tos/cn/hashB/media-audio-und-mp4a/?a=1",
    }
    const offer = mediaFilter.buildMediaOfferPayload(entry, {
      headers: { Referer: "https://www.douyin.com/", Cookie: "s=1" },
      audioHeaders: { Referer: "https://www.douyin.com/", Cookie: "s=2" },
      pageUrl: "https://www.douyin.com/video/123",
    })
    assert.equal(offer.type, "offer_download")
    assert.equal(offer.url, entry.mediaUrl)
    assert.equal(offer.filename, "抖音演示.mp4")
    assert.equal(offer.file_size, 48_000_000)
    assert.equal(offer.media_selection.audio_url, entry.pairedAudioUrl)
    assert.equal(offer.media_selection.audio_headers.Cookie, "s=2")

    const t = (_k, fb) => fb
    assert.equal(panelModel.formatDownloadFeedback({ ok: true, pendingConfirmation: true }, false, t).isError, false)
    assert.match(
      panelModel.formatDownloadFeedback({ ok: true, pendingConfirmation: true }, false, t).text,
      /confirmation/i,
    )
    assert.match(panelModel.formatDownloadFeedback({ ok: true, accepted: true }, false, t).text, /started/i)
    assert.match(panelModel.formatDownloadFeedback({ ok: true, accepted: true }, true, t).text, /Live recording/i)
    const disc = panelModel.formatDownloadFeedback({ ok: false, error: "Error: ADM daemon disconnected" }, false, t)
    assert.equal(disc.isError, true)
    assert.match(disc.text, /not connected/i)
    const subDone = panelModel.formatDownloadFeedback(
      { ok: true, accepted: true, subtitle: true, taskId: "t1", fallbackUsed: null },
      false,
      t,
    )
    assert.equal(subDone.isError, false)
    assert.match(subDone.text, /Subtitle downloaded/i)
    const subInvalid = panelModel.formatDownloadFeedback(
      { ok: false, subtitle: true, downsubRecommended: true, error: "subtitle link unavailable" },
      false,
      t,
    )
    assert.equal(subInvalid.isError, true)
    assert.match(subInvalid.text, /DownSub/)
  })

  it("wires media/stream_pairing.js consistently across Chromium, Firefox, Popup, and build.mjs", () => {
    const chromeManifest = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.json"), "utf8"))
    const ffManifest = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.firefox.json"), "utf8"))
    const popupHtml = fs.readFileSync(path.join(extDir, "ui", "popup.html"), "utf8")
    const buildJs = fs.readFileSync(path.join(extDir, "build.mjs"), "utf8")
    const bgJs = fs.readFileSync(path.join(extDir, "background", "index.js"), "utf8")

    assert.ok(chromeManifest.content_scripts[0].js.includes("media/stream_pairing.js"))
    assert.ok(ffManifest.content_scripts[0].js.includes("media/stream_pairing.js"))
    assert.ok(ffManifest.background.scripts.includes("media/stream_pairing.js"))
    assert.ok(popupHtml.includes("media/stream_pairing.js"))
    assert.ok(buildJs.includes('"media/stream_pairing.js"'))
    assert.ok(bgJs.includes('"/media/stream_pairing.js"'))
  })
})
