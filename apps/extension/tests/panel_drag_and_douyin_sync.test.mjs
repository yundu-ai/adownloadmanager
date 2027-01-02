import assert from "node:assert/strict"
import fs from "node:fs"
import { createRequire } from "node:module"
import path from "node:path"
import { describe, it } from "node:test"
import { fileURLToPath } from "node:url"
import vm from "node:vm"

const require = createRequire(import.meta.url)
const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")

const panelModel = require("../content/panel_model.js")
const streamPairing = require("../media/stream_pairing.js")
const activeBinding = require("../media/active_binding.js")
const enrichmentView = require("../content/enrichment_view.js")

describe("ADM Extension Draggable Panel UX & Douyin Anti-Mismatch Pairing", () => {
  it("clamps dragged panel coordinates inside viewport and flips menu placement near edges", () => {
    const vp = { width: 1280, height: 720 }
    const sz = { width: 140, height: 32 }

    assert.deepEqual(panelModel.clampPanelPosition({ left: -40, top: -20 }, sz, vp, 8), { left: 8, top: 8 })
    assert.deepEqual(panelModel.clampPanelPosition({ left: 1500, top: 900 }, sz, vp, 8), {
      left: 1280 - 140 - 8,
      top: 720 - 32 - 8,
    })

    // Bottom-left bar opens menu upwards and left-aligned so nothing clips offscreen
    const bl = panelModel.computeMenuPlacement({ left: 12, right: 152, top: 670, bottom: 702 }, vp, {
      width: 300,
      height: 340,
    })
    assert.equal(bl.openUp, true)
    assert.equal(bl.alignLeft, true)

    // Top-right bar opens downwards and right-aligned
    const tr = panelModel.computeMenuPlacement({ left: 1100, right: 1240, top: 20, bottom: 52 }, vp, {
      width: 300,
      height: 340,
    })
    assert.equal(tr.openUp, false)
    assert.equal(tr.alignLeft, false)
  })

  it("supports pointer dragging on ShadowPanel, persists custom position, blocks accidental click, and resets on dblclick", () => {
    const store = new Map()
    const elements = new Map()
    const barRect = { left: 900, top: 24, right: 1040, bottom: 56, width: 140, height: 32 }
    const windowListeners = new Map()
    const dispatchWindow = (type, ev = {}) => {
      for (const fn of windowListeners.get(type) || []) {
        fn({ stopPropagation() {}, preventDefault() {}, ...ev })
      }
    }

    function mkStub(cls) {
      const listeners = new Map()
      const classes = new Set()
      const obj = {
        cls,
        title: "",
        textContent: "",
        style: {},
        classList: {
          add: (c) => classes.add(c),
          remove: (c) => classes.delete(c),
          toggle: (c, v) => (v ? classes.add(c) : classes.delete(c)),
          contains: (c) => classes.has(c),
        },
        setPointerCapture() {},
        releasePointerCapture() {},
        getBoundingClientRect: () => barRect,
        addEventListener(type, fn) {
          if (!listeners.has(type)) listeners.set(type, [])
          listeners.get(type).push(fn)
        },
        dispatch(type, ev = {}) {
          for (const fn of listeners.get(type) || []) fn({ stopPropagation() {}, preventDefault() {}, ...ev })
        },
        appendChild() {},
      }
      elements.set(cls, obj)
      return obj
    }

    const hostEl = {
      style: {},
      isConnected: false,
      attachShadow() {
        const wrap = mkStub(".adm-wrap")
        const bar = mkStub(".adm-bar")
        const handle = mkStub(".adm-drag-handle")
        const btn = mkStub(".adm-btn")
        const hide = mkStub(".adm-hide-btn")
        const toast = mkStub(".adm-toast")
        const menu = mkStub(".adm-menu")
        const map = {
          ".adm-wrap": wrap,
          ".adm-bar": bar,
          ".adm-drag-handle": handle,
          ".adm-btn": btn,
          ".adm-hide-btn": hide,
          ".adm-toast": toast,
          ".adm-menu": menu,
        }
        return { innerHTML: "", querySelector: (sel) => map[sel] }
      },
    }

    const mockVideo = {
      tagName: "VIDEO",
      paused: false,
      ended: false,
      readyState: 4,
      currentSrc: "https://cdn.test/v.mp4",
      isConnected: true,
      getBoundingClientRect: () => ({ left: 200, top: 16, right: 1050, bottom: 500, width: 850, height: 484 }),
    }

    const sandbox = {
      console,
      setTimeout: (fn) => {
        void fn
        return 1
      },
      clearTimeout() {},
      queueMicrotask: (fn) => fn(),
      requestAnimationFrame: (fn) => {
        fn()
        return 1
      },
      cancelAnimationFrame() {},
      MutationObserver: class {
        observe() {}
        disconnect() {}
      },
      AdmPanelModel: panelModel,
      innerWidth: 1280,
      innerHeight: 720,
      localStorage: {
        getItem: (k) => (store.has(k) ? store.get(k) : null),
        setItem: (k, v) => store.set(k, String(v)),
        removeItem: (k) => store.delete(k),
      },
      location: { href: "https://www.douyin.com/", hostname: "www.douyin.com" },
      document: {
        title: "Douyin",
        documentElement: {
          appendChild(child) {
            child.isConnected = true
          },
        },
        body: {},
        fullscreenElement: null,
        createElement: (tag) => (tag === "adm-download-panel" ? hostEl : mkStub(tag)),
        getElementsByTagName: (tag) => (tag === "video" ? [mockVideo] : []),
        addEventListener() {},
        removeEventListener() {},
      },
      addEventListener(type, fn) {
        if (!windowListeners.has(type)) windowListeners.set(type, [])
        windowListeners.get(type).push(fn)
      },
      removeEventListener(type, fn) {
        const list = windowListeners.get(type)
        if (list) windowListeners.set(type, list.filter((item) => item !== fn))
      },
      chrome: { i18n: { getMessage: () => "" }, runtime: { sendMessage: async () => ({}) } },
    }
    sandbox.window = sandbox
    sandbox.globalThis = sandbox
    const ctx = vm.createContext(sandbox)
    vm.runInContext(fs.readFileSync(path.join(extDir, "content/shadow_panel.js"), "utf8"), ctx)

    const bar = sandbox.__adm_floating_bar__
    bar.addMedia({ mediaUrl: "https://cdn.test/v.mp4", mediaKind: "mp4" })
    assert.equal(hostEl.style.display, "block")

    // Drag bar from (900, 24) by (-700, +300) -> expected (200, 324)
    const barEl = elements.get(".adm-bar")
    const btnEl = elements.get(".adm-btn")
    const handleEl = elements.get(".adm-drag-handle")
    barEl.dispatch("pointerdown", {
      button: 0,
      pointerType: "mouse",
      pointerId: 1,
      clientX: 920,
      clientY: 36,
      target: btnEl,
    })
    dispatchWindow("pointermove", { pointerId: 1, clientX: 220, clientY: 336 })
    dispatchWindow("pointerup", { pointerId: 1, clientX: 220, clientY: 336 })

    assert.deepEqual(bar.customPos, { left: 200, top: 324 })
    assert.equal(hostEl.style.left, "200px")
    assert.equal(hostEl.style.top, "324px")
    assert.equal(hostEl.style.right, "auto")
    assert.ok(store.has("__adm_panel_pos_v1__"), "dragged position must persist in localStorage")

    // Immediate click after drag must be suppressed (menu stays closed)
    btnEl.dispatch("click")
    assert.equal(bar.menuOpen, false)

    // Subsequent refreshPosition (e.g. scroll) keeps custom dragged position instead of snapping back
    bar.refreshPosition()
    assert.equal(hostEl.style.left, "200px")
    assert.equal(hostEl.style.top, "324px")

    // Double-clicking drag handle resets back to automatic player anchor
    handleEl.dispatch("dblclick")
    assert.equal(bar.customPos, null)
    assert.equal(store.has("__adm_panel_pos_v1__"), false)
    assert.equal(hostEl.style.left, "auto")
  })

  it("prevents Douyin feed shared l= logid from cross-pairing different videos' audio tracks", () => {
    const sharedL = "20261215143022SHAREDFEED01"
    const v1 = {
      mediaUrl: `https://v26-web.douyinvod.com/tos/v1/media-video-avc1/?l=${sharedL}&mime_type=video_mp4&br=2000`,
      mediaKind: "mp4",
      mime: "video/mp4",
      pageUrl: "https://www.douyin.com/",
      detectedAt: 1000,
      boundBlobUrl: "blob:https://www.douyin.com/card-1",
    }
    const a1 = {
      mediaUrl: `https://v26-web.douyinvod.com/tos/a1/media-audio-und-mp4a/?l=${sharedL}&mime_type=audio_mp4&br=128`,
      mediaKind: "m4a",
      mime: "audio/mp4",
      pageUrl: "https://www.douyin.com/",
      detectedAt: 1005,
      boundBlobUrl: "blob:https://www.douyin.com/card-1",
    }
    const v2 = {
      mediaUrl: `https://v26-web.douyinvod.com/tos/v2/media-video-avc1/?l=${sharedL}&mime_type=video_mp4&br=2200`,
      mediaKind: "mp4",
      mime: "video/mp4",
      pageUrl: "https://www.douyin.com/",
      detectedAt: 1010,
      boundBlobUrl: "blob:https://www.douyin.com/card-2",
    }
    const unboundOtherAudio = {
      mediaUrl: `https://v26-web.douyinvod.com/tos/a3/media-audio-und-mp4a/?l=${sharedL}&mime_type=audio_mp4&br=128`,
      mediaKind: "m4a",
      mime: "audio/mp4",
      pageUrl: "https://www.douyin.com/",
      detectedAt: 1012,
    }
    const unboundVideo = {
      mediaUrl: `https://v26-web.douyinvod.com/tos/v3/media-video-avc1/?l=${sharedL}&mime_type=video_mp4&br=1800`,
      mediaKind: "mp4",
      mime: "video/mp4",
      pageUrl: "https://www.douyin.com/",
      detectedAt: 1006,
    }

    streamPairing.pairTabMediaEntries([v1, a1, v2, unboundOtherAudio, unboundVideo])
    assert.equal(v1.pairedAudioUrl, a1.mediaUrl)
    assert.equal(v2.pairedAudioUrl, null, "bound video 2 must not grab unbound audio from another card via shared l=")
    assert.equal(
      unboundVideo.pairedAudioUrl,
      unboundOtherAudio.mediaUrl,
      "unbound video must never steal card-1's bound audio",
    )

    // Once card-2's real audio binds to card-2 blob, pairing locks immediately
    const a2 = {
      mediaUrl: `https://v26-web.douyinvod.com/tos/a2/media-audio-und-mp4a/?l=${sharedL}&mime_type=audio_mp4&br=128`,
      mediaKind: "m4a",
      mime: "audio/mp4",
      pageUrl: "https://www.douyin.com/",
      detectedAt: 1200,
      boundBlobUrl: "blob:https://www.douyin.com/card-2",
    }
    streamPairing.pairTabMediaEntries([v1, a1, v2, a2, unboundOtherAudio])
    assert.equal(v2.pairedAudioUrl, a2.mediaUrl)

    // applyEnrichmentToPanel preserves freshly sniffed local streams while honoring excludeMediaUrls
    const panel = {
      mediaItems: new Map([
        [v2.mediaUrl, v2],
        [a2.mediaUrl, a2],
        ["https://cdn.douyin.com/ads/ad.mp4", { mediaUrl: "https://cdn.douyin.com/ads/ad.mp4", mediaKind: "mp4" }],
      ]),
      blobTracker: activeBinding.createBlobBindingTracker(),
      subtitleState: { tracks: [] },
    }
    enrichmentView.applyEnrichmentToPanel(panel, {
      entries: [{ mediaUrl: v2.mediaUrl, mediaKind: "mp4", enrichedFilename: "Author - Clip.mp4" }],
      enrichment: { excludeMediaUrls: ["https://cdn.douyin.com/ads/ad.mp4"] },
    })
    assert.ok(panel.mediaItems.has(a2.mediaUrl), "in-flight local audio stream must not be wiped by enrichment")
    assert.equal(panel.mediaItems.has("https://cdn.douyin.com/ads/ad.mp4"), false)
    assert.equal(panel.mediaItems.get(v2.mediaUrl).boundBlobUrl, "blob:https://www.douyin.com/card-2")
  })
})
