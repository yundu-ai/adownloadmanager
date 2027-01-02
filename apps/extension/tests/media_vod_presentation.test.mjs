import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { describe, it } from "node:test"

const require = createRequire(import.meta.url)
const presentation = require("../content/media_presentation.js")
const enrichmentView = require("../content/enrichment_view.js")
const panelModel = require("../content/panel_model.js")
const rules = require("../media/rules_engine.js")
const { mergeTabMediaEntry } = require("../background/offer_manager.js")

const PAGE_TITLE = "测试视频标题"
const MANIFEST_URL = "https://cableav.video/play/kanav/128601.m3u8"
const probe = {
  manifest_url: MANIFEST_URL,
  protocol: "HLS",
  is_live: false,
  duration_secs: 1757.966667,
  video_variants: [{ id: "hls_v_0", label: "HLS Stream (585 fragments)" }],
  audio_tracks: [],
  subtitle_tracks: [],
}
const staleEntry = {
  mediaUrl: MANIFEST_URL,
  mediaKind: "hls",
  pageTitle: PAGE_TITLE,
  isLive: true,
}

describe("ADM VOD identification and HLS presentation", () => {
  it("uses the full probe result for VOD state, duration, title, and a single friendly HLS option", () => {
    const model = panelModel.buildPanelMenuModel(probe, staleEntry)
    assert.equal(model.isLive, false)
    assert.equal(model.liveAction, null)
    assert.equal(model.durationSeconds, 1757.966667)
    assert.equal(model.durationLabel, "29:18")
    assert.equal(model.displayTitle, PAGE_TITLE)
    assert.equal(model.items.length, 1)
    assert.equal(model.items[0].isLive, false)
    assert.match(model.items[0].label, /HLS Stream/)
    assert.equal(model.items[0].labelKey, "panel_original_quality")
    assert.equal(
      presentation.formatPanelItemLabel(model.items[0], (key, fallback) => (key === "panel_original_quality" ? "原始画质" : fallback)),
      "原始画质",
    )
    const bar = panelModel.computeFloatingButtonAppearance([presentation.resolveSelectedEntryForPresentation(staleEntry, new Map([[MANIFEST_URL, probe]]))], { tracks: [] }, (_, fallback) => fallback)
    assert.equal(bar.anyLive, false)
    assert.equal(bar.text, "⬇ ADM (1)")
  })

  it("lets false probe results override stale live hints in renderers", () => {
    assert.equal(presentation.resolveIsLive(probe, staleEntry), false)
    assert.equal(presentation.resolveIsLive({ is_live: true }, staleEntry), true)
    assert.equal(presentation.resolveIsLive(null, staleEntry), true)
    assert.equal(rules.buildVariantMenuModel(probe, staleEntry).isLive, false)
    assert.equal(rules.buildPopupMediaPickerModel(probe, staleEntry).isLive, false)
    assert.equal(rules.buildPopupMediaPickerModel({ ...probe, is_drm_protected: true }, staleEntry).isLive, false)
  })

  it("collapses HLS transport segments into the manifest while preserving standalone TS files", () => {
    const tsEntries = [1, 2, 3].map((n) => ({
      mediaUrl: `https://cdn.example/${n}.ts`,
      mediaKind: "ts",
      isLive: false,
    }))
    const selector = panelModel.buildStreamSelectorItems([...tsEntries, staleEntry], new Map([[MANIFEST_URL, probe]]))
    assert.deepEqual(selector.map((item) => item.mediaUrl), [MANIFEST_URL])
    assert.equal(selector[0].isLive, false)
    assert.equal(selector[0].badge, "HLS")
    assert.equal(presentation.filterVisibleMediaEntries(tsEntries).length, 3)
  })

  it("allows an explicit newer live hint to clear the previous panel and background state", () => {
    const cleared = enrichmentView.mergeEnrichedMediaEntry(
      { ...staleEntry, isLive: true, durationSeconds: null },
      { ...staleEntry, isLive: false, durationSeconds: 1757.966667 },
    )
    assert.equal(cleared.isLive, false)
    assert.equal(cleared.durationSeconds, 1757.966667)
    assert.equal(enrichmentView.mergeEnrichedMediaEntry(cleared, { mediaUrl: MANIFEST_URL }).isLive, false)
    assert.equal(enrichmentView.mergeEnrichedMediaEntry(cleared, { mediaUrl: MANIFEST_URL, isLive: true }).isLive, true)

    const tabMedia = new Map()
    mergeTabMediaEntry(tabMedia, 7, { ...staleEntry, isLive: true, isLiveReliable: false })
    const corrected = mergeTabMediaEntry(tabMedia, 7, { ...staleEntry, isLive: false, isLiveReliable: true })
    assert.equal(corrected.changed, true)
    assert.equal(corrected.entry.isLive, false)
    const lateUnreliable = mergeTabMediaEntry(tabMedia, 7, { ...staleEntry, isLive: true, isLiveReliable: false })
    assert.equal(lateUnreliable.changed, false)
    assert.equal(lateUnreliable.entry.isLive, false)
  })

  it("formats durations and reads finite media element durations from the page DOM", () => {
    assert.equal(presentation.formatDurationLabel(1757.966667), "29:18")
    assert.equal(presentation.formatDurationLabel(3723), "1:02:03")
    assert.equal(presentation.formatDurationLabel(0), "")
    const video = {
      tagName: "VIDEO",
      duration: 1757.966667,
      getAttribute: (name) => (name === "src" ? MANIFEST_URL : null),
    }
    const doc = {
      querySelectorAll: (selector) => (selector.startsWith("video") ? [video] : []),
    }
    const found = panelModel.collectDomMediaElements(doc, "https://cableav.video/v/199894", PAGE_TITLE, {})
    assert.equal(found.length, 1)
    assert.equal(found[0].durationSeconds, 1757.966667)
    assert.equal(found[0].isLive, false)
  })
})
