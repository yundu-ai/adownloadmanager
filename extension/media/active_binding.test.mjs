import assert from "node:assert/strict"
import fs from "node:fs"
import { createRequire } from "node:module"
import path from "node:path"
import { describe, it } from "node:test"

const require = createRequire(import.meta.url)
const activeBinding = require("./active_binding.js")
const streamPairing = require("./stream_pairing.js")
const captureEngine = require("./capture_engine.js")
const enrichmentView = require("../content/enrichment_view.js")
const panelModel = require("../content/panel_model.js")

const extDir = path.resolve(path.dirname(new URL(import.meta.url).pathname), "..")

describe("ADM Active Video <-> Real Stream Binding (Anti-Mismatch on Multi-Video Feeds)", () => {
  it("extracts deterministic fingerprints from head bytes and embedded MP4 moof/moov boxes", () => {
    const buf = new Uint8Array(128)
    for (let i = 0; i < buf.length; i++) buf[i] = (i * 7 + 3) & 0xff
    // Place an MP4 'moof' box header at offset 64
    buf[68] = 0x6d
    buf[69] = 0x6f
    buf[70] = 0x6f
    buf[71] = 0x66
    const fps = activeBinding.extractBufferFingerprints(buf.buffer)
    assert.ok(fps.length >= 2, `expected head + moof fingerprints, got ${fps.length}`)
    assert.equal(fps[0].length, 64)

    // Slice starting right at the moof box still shares the box fingerprint
    const sliced = buf.slice(64)
    const sliceFps = activeBinding.extractBufferFingerprints(sliced)
    assert.ok(fps.includes(sliceFps[0]), "sliced chunk must match embedded box fingerprint")
  })

  it("locks onto the actively playing MSE blob video in a 3-video Douyin feed instead of the first SSR video", () => {
    const ssrVideo = {
      mediaUrl:
        "https://v26-web-prime.douyinvod.com/video/tos/cn/tos-cn-vd-0026/video-1-ssr/media-video-avc1/?is_ssr=1&fid=111",
      mediaKind: "mp4",
      mime: "video/mp4",
      detectedAt: 1000,
    }
    const ssrAudio = {
      mediaUrl:
        "https://v26-web-prime.douyinvod.com/video/tos/cn/tos-cn-ve-15/audio-1-ssr/media-audio-und-mp4a/?is_ssr=1&fid=111",
      mediaKind: "m4a",
      mime: "audio/mp4",
      detectedAt: 1005,
    }
    const activeVideo = {
      mediaUrl:
        "https://v26-web-prime.douyinvod.com/video/tos/cn/tos-cn-vd-0026/video-3-basketball/media-video-avc1/?fid=333",
      mediaKind: "mp4",
      mime: "video/mp4",
      detectedAt: 185000,
    }
    const activeAudio = {
      mediaUrl:
        "https://v26-web-prime.douyinvod.com/video/tos/cn/tos-cn-ve-15/audio-3-basketball/media-audio-und-mp4a/?fid=333",
      mediaKind: "m4a",
      mime: "audio/mp4",
      detectedAt: 185010,
    }
    const nextPreloadVideo = {
      mediaUrl:
        "https://v26-web-prime.douyinvod.com/video/tos/cn/tos-cn-vd-0026/video-4-preload/media-video-avc1/?fid=444",
      mediaKind: "mp4",
      mime: "video/mp4",
      detectedAt: 186000,
    }

    const panel = {
      mediaItems: new Map([
        [ssrVideo.mediaUrl, { ...ssrVideo }],
        [ssrAudio.mediaUrl, { ...ssrAudio }],
        [activeVideo.mediaUrl, { ...activeVideo }],
        [activeAudio.mediaUrl, { ...activeAudio }],
        [nextPreloadVideo.mediaUrl, { ...nextPreloadVideo }],
      ]),
      blobTracker: activeBinding.createBlobBindingTracker(),
      activeMediaEl: { currentSrc: "blob:https://www.douyin.com/active-basketball-blob" },
      // Simulate previously stuck selection on SSR video 1 from 3 minutes ago
      selectedMediaUrl: ssrVideo.mediaUrl,
      userSelectedMediaUrl: null,
      preferredMediaUrls: [],
    }

    // Bind blob URLs discovered via MSE SourceBuffer fingerprinting
    enrichmentView.syncBlobBindingToPanel(
      panel,
      "blob:https://www.douyin.com/ssr-1-blob",
      ssrVideo.mediaUrl,
      "video/mp4",
    )
    enrichmentView.syncBlobBindingToPanel(
      panel,
      "blob:https://www.douyin.com/ssr-1-blob",
      ssrAudio.mediaUrl,
      "audio/mp4",
    )
    enrichmentView.syncBlobBindingToPanel(
      panel,
      "blob:https://www.douyin.com/active-basketball-blob",
      activeVideo.mediaUrl,
      "video/mp4",
    )
    enrichmentView.syncBlobBindingToPanel(
      panel,
      "blob:https://www.douyin.com/active-basketball-blob",
      activeAudio.mediaUrl,
      "audio/mp4",
    )
    enrichmentView.syncBlobBindingToPanel(
      panel,
      "blob:https://www.douyin.com/preload-4-blob",
      nextPreloadVideo.mediaUrl,
      "video/mp4",
    )

    streamPairing.pairTabMediaEntries(panel.mediaItems.values())

    // Strict audio pairing: video 3 must pair ONLY with audio 3, never with SSR audio 1
    const v3 = panel.mediaItems.get(activeVideo.mediaUrl)
    assert.equal(v3.pairedAudioUrl, activeAudio.mediaUrl)
    const v4 = panel.mediaItems.get(nextPreloadVideo.mediaUrl)
    assert.equal(
      v4.pairedAudioUrl,
      null,
      "preload video without matching blob audio must not steal another video's audio",
    )

    // Active stream selection must pick activeVideo (video 3), NEVER ssrVideo (video 1) or preload (video 4)
    globalThis.AdmPanelModel = panelModel
    globalThis.AdmActiveBinding = activeBinding
    const { selected } = enrichmentView.resolveSelectedEntryForPanel(panel)
    assert.equal(selected.mediaUrl, activeVideo.mediaUrl)

    // Enrichment scoped to activeMediaUrls must tag ONLY activeVideo/activeAudio, leaving SSR video untouched
    const activeUrls = activeBinding.resolveActiveBoundUrls(
      panel.activeMediaEl,
      panel.blobTracker,
      panel.mediaItems.values(),
    ).matchedUrls
    const enriched = captureEngine.applyEnrichmentToTabMedia(
      Array.from(panel.mediaItems.values()),
      {
        filename: "篮球答案 - 裁判驱赶球迷出场.mp4",
        title: "篮球答案 - 裁判驱赶球迷出场",
        tags: ["douyin", "篮球答案"],
      },
      activeUrls,
    )
    const enrichedV3 = enriched.entries.find((e) => e.mediaUrl === activeVideo.mediaUrl)
    const untouchedV1 = enriched.entries.find((e) => e.mediaUrl === ssrVideo.mediaUrl)
    assert.equal(enrichedV3.enrichedFilename, "篮球答案 - 裁判驱赶球迷出场.mp4")
    assert.equal(untouchedV1.enrichedFilename || null, null)
  })

  it("matches direct <video src> URLs and falls back to newest stream when no blob binding exists", () => {
    const oldEntry = { mediaUrl: "https://cdn.test/first.mp4", mediaKind: "mp4", detectedAt: 1000 }
    const newEntry = { mediaUrl: "https://cdn.test/second.webm", mediaKind: "webm", detectedAt: 9000 }

    const directRes = activeBinding.resolveActiveBoundUrls(
      { currentSrc: "https://cdn.test/second.webm?range=0-1024" },
      null,
      [oldEntry, newEntry],
    )
    assert.deepEqual(directRes.matchedUrls, [newEntry.mediaUrl])

    const items = [
      { mediaUrl: oldEntry.mediaUrl, entry: oldEntry },
      { mediaUrl: newEntry.mediaUrl, entry: newEntry },
    ]
    const picked = activeBinding.selectActiveStream(items, { activeBoundUrls: [] })
    assert.equal(picked.mediaUrl, newEntry.mediaUrl)
  })

  it("registers media/active_binding.js consistently across Chromium, Firefox, build.mjs, and background", () => {
    const chromeMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.json"), "utf8"))
    const ffMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.firefox.json"), "utf8"))
    const buildSrc = fs.readFileSync(path.join(extDir, "build.mjs"), "utf8")
    const bgSrc = fs.readFileSync(path.join(extDir, "background", "index.js"), "utf8")
    assert.ok(chromeMf.content_scripts[0].js.includes("media/active_binding.js"))
    assert.ok(ffMf.content_scripts[0].js.includes("media/active_binding.js"))
    assert.ok(ffMf.background.scripts.includes("media/active_binding.js"))
    assert.ok(buildSrc.includes('"media/active_binding.js"'))
    assert.ok(bgSrc.includes('"/media/active_binding.js"'))
  })
})
