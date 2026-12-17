import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { describe, it } from "node:test"

import * as fc from "fast-check"

const require = createRequire(import.meta.url)
const { detectNativeExtension, buildMediaFilename } = require("../media/filter.js")
const { collectFieldsForRule, matchResponseByKey } = require("../media/capture_engine.js")
const { classifyMediaResponse } = require("../media/rules_engine.js")
const { mapManifestProbeSubtitles, mergeAndDeduplicateSubtitles } = require("../subtitles/sniffer.js")
const { createBlobBindingTracker, selectActiveStream } = require("../media/active_binding.js")
const { scoreAudioCandidate, pairTabMediaEntries } = require("../media/stream_pairing.js")
const { clampPanelPosition } = require("../content/panel_model.js")

const DOUBLE_MEDIA_EXT_RE =
  /\.(mp4|m4v|m4s|mkv|webm|weba|flv|ts|m2ts|mov|avi|ogv|3gp|m4a|mp3|aac|ogg|oga|opus|flac|wav|m3u8|mpd)\.(mp4|m4v|m4s|mkv|webm|weba|flv|ts|m2ts|mov|avi|ogv|3gp|m4a|mp3|aac|ogg|oga|opus|flac|wav|m3u8|mpd)$/i
// oxlint-disable-next-line no-control-regex
const ILLEGAL_FILENAME_RE = /[<>:"/\\|?*\x00-\x1f]/

const NON_MANIFEST_MIMES = [
  "video/mp4",
  "video/webm",
  "video/x-matroska",
  "video/x-m4v",
  "video/ogg",
  "video/x-flv",
  "audio/mp4",
  "audio/mpeg",
  "audio/webm",
  "audio/ogg",
  "audio/flac",
  "audio/wav",
  "",
]
const NON_MANIFEST_EXTS = ["mp4", "mkv", "webm", "m4v", "m4s", "m4a", "mp3", "aac", "ogg", "flac", "wav", "flv", "ts"]

describe("P-29: detectNativeExtension & buildMediaFilename", () => {
  it("never produces double media suffixes, preserves native extension, strips illegal chars, and is idempotent", async () => {
    const entryArb = fc.record({
      mime: fc.constantFrom(...NON_MANIFEST_MIMES),
      mediaKind: fc.constantFrom("mp4", "webm", "mkv", "m4a", "mp3", "ogg", "flv", "ts"),
      urlExt: fc.constantFrom(...NON_MANIFEST_EXTS),
      urlStem: fc.stringMatching(/^[a-zA-Z0-9_-]{1,24}$/),
    })
    const titleArb = fc.oneof(
      fc.string({ minLength: 0, maxLength: 180 }),
      fc
        .tuple(
          fc.stringMatching(/^[a-zA-Z0-9 _-]{1,30}$/),
          fc.constantFrom(".mp4", ".webm", ".mkv", ".mp4.webm", ".mkv.mp4", ".ts.m4a"),
        )
        .map(([stem, suffix]) => `${stem}${suffix}`),
    )

    await fc.assert(
      fc.property(entryArb, titleArb, (spec, title) => {
        const entry = {
          mime: spec.mime,
          mediaKind: spec.mediaKind,
          mediaUrl: `https://cdn.example.com/media/${spec.urlStem}.${spec.urlExt}`,
        }
        const nativeExt = detectNativeExtension(entry)
        assert.ok(nativeExt && !nativeExt.includes(".") && nativeExt === nativeExt.toLowerCase())

        const filename = buildMediaFilename(entry, title)
        assert.ok(filename.length > 0)
        assert.equal(ILLEGAL_FILENAME_RE.test(filename), false, `illegal chars in ${filename}`)
        assert.equal(DOUBLE_MEDIA_EXT_RE.test(filename), false, `double media suffix in ${filename}`)
        assert.ok(filename.toLowerCase().endsWith(`.${nativeExt}`), `expected ${filename} to end with .${nativeExt}`)
        assert.equal(buildMediaFilename(entry, filename), filename, `not idempotent for ${filename}`)
      }),
      { numRuns: 250 },
    )
  })

  it("keeps manifest filenames idempotent and free of illegal chars or double suffixes", async () => {
    const titleArb = fc.oneof(
      fc.string({ minLength: 0, maxLength: 180 }),
      fc
        .tuple(
          fc.stringMatching(/^[a-zA-Z0-9 _-]{1,30}$/),
          fc.constantFrom(".mp4", ".webm", ".mp4.webm", ".m3u8", ".mpd"),
        )
        .map(([stem, suffix]) => `${stem}${suffix}`),
    )

    await fc.assert(
      fc.property(fc.constantFrom("hls", "dash"), titleArb, (kind, title) => {
        const entry = {
          mediaKind: kind,
          mediaUrl: `https://cdn.example.com/live/master.${kind === "hls" ? "m3u8" : "mpd"}`,
        }
        const filename = buildMediaFilename(entry, title)
        assert.ok(filename.length > 0)
        assert.equal(ILLEGAL_FILENAME_RE.test(filename), false)
        assert.equal(DOUBLE_MEDIA_EXT_RE.test(filename), false, `double suffix in ${filename}`)
        assert.equal(buildMediaFilename(entry, filename), filename, `not idempotent for ${filename}`)
      }),
      { numRuns: 150 },
    )
  })
})

describe("P-30: capture_engine field order invariance & exact match_key_path lookup", () => {
  it("is invariant to key declaration order in rule.fields and never falls back to items[0]", async () => {
    const itemArb = fc.record({
      aweme_id: fc.stringMatching(/^[0-9]{6,12}$/),
      desc: fc.stringMatching(/^[a-zA-Z0-9 _-]{2,24}$/).map((s) => s.trim() || "clip"),
      author: fc.stringMatching(/^[a-zA-Z0-9_-]{2,16}$/),
    })

    await fc.assert(
      fc.property(
        fc.uniqueArray(itemArb, { minLength: 2, maxLength: 8, selector: (x) => x.aweme_id }),
        fc.nat(),
        fc.stringMatching(/^[0-9]{6,12}$/),
        (items, pickSeed, missingId) => {
          const target = items[pickSeed % items.length]
          const baseEntries = [
            [
              "title",
              [
                {
                  kind: "response_json",
                  url_patterns: ["/aweme/v1/feed"],
                  match_key_path: "aweme_list[*].aweme_id",
                  json_path: "aweme_list[*].desc",
                },
              ],
            ],
            [
              "author",
              [
                {
                  kind: "response_json",
                  url_patterns: ["/aweme/v1/feed"],
                  match_key_path: "aweme_list[*].aweme_id",
                  json_path: "aweme_list[*].author",
                },
              ],
            ],
            ["video_id", [{ kind: "url_param", param: "modal_id" }]],
          ]

          const forwardRule = { id: "r1", fields: Object.fromEntries(baseEntries) }
          const reverseRule = { id: "r1", fields: Object.fromEntries(baseEntries.toReversed()) }
          const responses = [{ url: "https://api.example.com/aweme/v1/feed", json: { aweme_list: items } }]
          const ctx = { pageUrl: `https://www.example.com/?modal_id=${target.aweme_id}`, responses }

          const fwd = collectFieldsForRule(forwardRule, ctx).fields
          const rev = collectFieldsForRule(reverseRule, ctx).fields
          assert.deepEqual(fwd, rev)
          assert.equal(fwd.video_id, target.aweme_id)
          assert.equal(fwd.title, target.desc)
          assert.equal(fwd.author, target.author)

          const direct = matchResponseByKey(
            { aweme_list: items },
            "aweme_list[*].aweme_id",
            "aweme_list[*].desc",
            new Set([target.aweme_id]),
          )
          assert.equal(direct, target.desc)

          if (!items.some((item) => item.aweme_id === missingId)) {
            const unmatched = collectFieldsForRule(forwardRule, {
              pageUrl: `https://www.example.com/?modal_id=${missingId}`,
              responses,
            }).fields
            assert.equal(unmatched.title, null)
            assert.equal(unmatched.author, null)
            assert.equal(
              matchResponseByKey(
                { aweme_list: items },
                "aweme_list[*].aweme_id",
                "aweme_list[*].desc",
                new Set([missingId]),
              ),
              null,
            )
          }
        },
      ),
      { numRuns: 150 },
    )
  })
})

describe("P-40: rules_engine classifyMediaResponse rejects .ts and text/html", () => {
  it("always returns null for video/mp2t (.ts without #EXTM3U) and text/html", async () => {
    const safeHeadArb = fc
      .string({ maxLength: 120 })
      .filter((s) => !s.trimStart().startsWith("#EXTM3U") && !s.includes("<MPD") && !s.includes("<mpd"))

    await fc.assert(
      fc.property(
        fc.stringMatching(/^[a-zA-Z0-9_-]{1,24}$/),
        fc.constantFrom("", "; charset=utf-8", "; codecs=avc1"),
        safeHeadArb,
        (seg, param, head) => {
          const tsUrl = `https://cdn.example.com/hls/${seg}.ts?token=abc`
          assert.equal(classifyMediaResponse(tsUrl, `video/mp2t${param}`, head), null)

          const htmlUrl = `https://www.example.com/watch/${seg}.html`
          assert.equal(classifyMediaResponse(htmlUrl, `text/html${param}`, `<!doctype html><html>${head}</html>`), null)
        },
      ),
      { numRuns: 150 },
    )
  })
})

describe("P-41: subtitles sniffer manifest probe & deduplication", () => {
  it("maps distinct track IDs to distinct URLs with zero loss and idempotent merge", async () => {
    const trackArb = fc.record({
      id: fc.stringMatching(/^[a-zA-Z0-9_-]{1,16}$/),
      language: fc.constantFrom("en", "zh-CN", "ja", "es", "fr", "de"),
      label: fc.stringMatching(/^[a-zA-Z0-9 _-]{1,20}$/),
      is_default: fc.boolean(),
    })

    await fc.assert(
      fc.property(
        fc.uniqueArray(trackArb, { minLength: 1, maxLength: 12, selector: (t) => t.id }),
        fc.uniqueArray(trackArb, { minLength: 0, maxLength: 6, selector: (t) => t.id }),
        (tracksA, tracksB) => {
          const mappedA = mapManifestProbeSubtitles({
            manifest_url: "https://cdn.example.com/master.m3u8",
            subtitle_tracks: tracksA,
          })
          const urls = new Set(mappedA.map((t) => t.url))
          assert.equal(urls.size, tracksA.length)

          const mergedOnce = mergeAndDeduplicateSubtitles([], mappedA)
          assert.equal(mergedOnce.length, tracksA.length)

          const mappedB = mapManifestProbeSubtitles({
            manifest_url: "https://cdn.example.com/master.m3u8",
            subtitle_tracks: tracksB,
          })
          const mergedAB = mergeAndDeduplicateSubtitles(mergedOnce, mappedB)
          const mergedABTwice = mergeAndDeduplicateSubtitles(mergedAB, mappedB)
          assert.deepEqual(mergedABTwice, mergedAB)
        },
      ),
      { numRuns: 150 },
    )
  })
})

describe("P-43: active_binding, stream_pairing, and panel_model invariants", () => {
  it("bounds blob tracker capacity and cleans up reverse index on eviction", async () => {
    await fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 6 }),
        fc.array(
          fc.record({
            blobIdx: fc.integer({ min: 0, max: 14 }),
            mediaIdx: fc.integer({ min: 0, max: 40 }),
          }),
          { minLength: 1, maxLength: 60 },
        ),
        (maxBlobs, ops) => {
          const tracker = createBlobBindingTracker(maxBlobs)
          const activeOrder = []
          const activeSet = new Set()
          const evictedBlobs = new Set()
          const blobUniqueUrls = new Map()

          for (const op of ops) {
            const blobUrl = `blob:https://example.com/b-${op.blobIdx}`
            const mediaUrl = `https://cdn.example.com/v/${op.blobIdx}/${op.mediaIdx}/stream.mp4`
            tracker.bind(blobUrl, mediaUrl)

            if (!activeSet.has(blobUrl)) {
              activeSet.add(blobUrl)
              activeOrder.push(blobUrl)
              if (activeOrder.length > maxBlobs) {
                const evicted = activeOrder.shift()
                activeSet.delete(evicted)
                evictedBlobs.add(evicted)
              }
            }
            let urls = blobUniqueUrls.get(blobUrl)
            if (!urls) {
              urls = new Set()
              blobUniqueUrls.set(blobUrl, urls)
            }
            urls.add(mediaUrl)
          }

          assert.ok(activeSet.size <= maxBlobs)
          for (const evicted of evictedBlobs) {
            if (activeSet.has(evicted)) continue
            assert.deepEqual(tracker.getBoundUrls(evicted), [])
            for (const u of blobUniqueUrls.get(evicted) || []) {
              assert.notEqual(tracker.getBlobForMediaUrl(u), evicted)
            }
          }
        },
      ),
      { numRuns: 150 },
    )
  })

  it("selectActiveStream prioritizes active bound video streams over newer unbound streams", async () => {
    await fc.assert(
      fc.property(
        fc.array(
          fc.record({
            id: fc.integer({ min: 1, max: 1000 }),
            detectedAt: fc.integer({ min: 1, max: 100000 }),
            isAudio: fc.boolean(),
          }),
          { minLength: 2, maxLength: 10 },
        ),
        fc.nat(),
        (specs, seed) => {
          const items = specs.map((s, idx) => ({
            mediaUrl: `https://cdn.example.com/stream-${idx}-${s.id}.mp4`,
            entry: {
              detectedAt: s.detectedAt,
              trackRole: s.isAudio ? "audio_only" : "video_only",
            },
          }))
          const videoItems = items.filter((item) => item.entry.trackRole !== "audio_only")
          if (videoItems.length === 0) return
          const target = videoItems[seed % videoItems.length]
          const selected = selectActiveStream(items, { activeBoundUrls: [target.mediaUrl] })
          assert.equal(selected?.mediaUrl, target.mediaUrl)
        },
      ),
      { numRuns: 150 },
    )
  })

  it("enforces strict cross-video, anti-self, and cross-page isolation in stream_pairing", async () => {
    await fc.assert(
      fc.property(
        fc.stringMatching(/^[0-9]{16,20}$/),
        fc.stringMatching(/^[a-z0-9]{6,10}$/),
        fc.stringMatching(/^[a-z0-9]{6,10}$/),
        (sharedLogId, idA, idB) => {
          if (idA === idB) return
          const pageA = `https://www.douyin.com/video/${idA}`
          const pageB = `https://www.douyin.com/video/${idB}`
          const videoA = {
            mediaUrl: `https://v3-web.douyinvod.com/media-video-avc1/${idA}?l=${sharedLogId}&br=2000`,
            mediaKind: "mp4",
            mime: "video/mp4",
            pageUrl: pageA,
            boundBlobUrl: `blob:https://www.douyin.com/${idA}`,
            detectedAt: 1000,
          }
          const audioA = {
            mediaUrl: `https://v3-web.douyinvod.com/media-audio-aac/${idA}?l=${sharedLogId}&br=128`,
            mediaKind: "m4a",
            mime: "audio/mp4",
            pageUrl: pageA,
            boundBlobUrl: `blob:https://www.douyin.com/${idA}`,
            detectedAt: 1005,
          }
          const videoB = {
            mediaUrl: `https://v3-web.douyinvod.com/media-video-avc1/${idB}?l=${sharedLogId}&br=2000`,
            mediaKind: "mp4",
            mime: "video/mp4",
            pageUrl: pageA,
            boundBlobUrl: `blob:https://www.douyin.com/${idB}`,
            detectedAt: 1010,
          }
          const audioB = {
            mediaUrl: `https://v3-web.douyinvod.com/media-audio-aac/${idB}?l=${sharedLogId}&br=128`,
            mediaKind: "m4a",
            mime: "audio/mp4",
            pageUrl: pageA,
            boundBlobUrl: `blob:https://www.douyin.com/${idB}`,
            detectedAt: 1012,
          }
          const otherPageAudio = { ...audioA, mediaUrl: `${audioA.mediaUrl}&x=1`, pageUrl: pageB }

          assert.equal(scoreAudioCandidate(videoA, videoA), -1)
          assert.equal(scoreAudioCandidate(audioA, audioA), -1)
          assert.equal(scoreAudioCandidate(videoA, audioB), -1)
          assert.equal(scoreAudioCandidate(videoB, audioA), -1)
          assert.equal(scoreAudioCandidate(videoA, otherPageAudio), -1)

          pairTabMediaEntries([videoA, audioA, videoB, audioB])
          assert.equal(videoA.pairedAudioUrl, audioA.mediaUrl)
          assert.equal(videoB.pairedAudioUrl, audioB.mediaUrl)
        },
      ),
      { numRuns: 150 },
    )
  })

  it("clampPanelPosition stays within viewport bounds and is idempotent", async () => {
    await fc.assert(
      fc.property(
        fc.record({ left: fc.integer({ min: -5000, max: 5000 }), top: fc.integer({ min: -5000, max: 5000 }) }),
        fc.record({ width: fc.integer({ min: 40, max: 600 }), height: fc.integer({ min: 24, max: 400 }) }),
        fc.record({ width: fc.integer({ min: 120, max: 3840 }), height: fc.integer({ min: 80, max: 2160 }) }),
        fc.integer({ min: 1, max: 40 }),
        (pos, panelSize, viewport, margin) => {
          const clamped = clampPanelPosition(pos, panelSize, viewport, margin)
          const maxLeft = Math.max(margin, viewport.width - panelSize.width - margin)
          const maxTop = Math.max(margin, viewport.height - panelSize.height - margin)

          assert.ok(clamped.left >= margin && clamped.left <= maxLeft)
          assert.ok(clamped.top >= margin && clamped.top <= maxTop)
          if (viewport.width >= panelSize.width + 2 * margin) {
            assert.ok(clamped.left + panelSize.width <= viewport.width - margin)
          }
          if (viewport.height >= panelSize.height + 2 * margin) {
            assert.ok(clamped.top + panelSize.height <= viewport.height - margin)
          }
          assert.deepEqual(clampPanelPosition(clamped, panelSize, viewport, margin), clamped)
        },
      ),
      { numRuns: 200 },
    )
  })
})
