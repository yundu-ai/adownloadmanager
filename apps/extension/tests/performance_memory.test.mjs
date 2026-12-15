import assert from "node:assert/strict"
import fs from "node:fs"
import { createRequire } from "node:module"
import path from "node:path"
import { describe, it } from "node:test"
import { fileURLToPath } from "node:url"
import vm from "node:vm"

const require = createRequire(import.meta.url)
const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")

const activeBinding = require("../media/active_binding.js")
const streamPairing = require("../media/stream_pairing.js")
const postCacheMod = require("../background/post_cache.js")
const offerMod = require("../background/offer_manager.js")
const captureBridge = require("../background/capture_bridge.js")

function runMainWorldScripts(fetchImpl) {
  const posted = []
  const listeners = new Map()
  class MockSourceBuffer {
    appendBuffer() {}
  }
  class MockMediaSource {}
  MockMediaSource.prototype.addSourceBuffer = function (mime) {
    const sb = new MockSourceBuffer()
    sb.mime = mime
    return sb
  }
  class MockXHR {
    constructor() {
      this._listeners = new Map()
      this.status = 200
      this.responseURL = ""
      this.responseType = ""
      this._headers = ""
      this._responseTextReads = 0
    }
    get responseText() {
      this._responseTextReads++
      return this._rawText || ""
    }
    open(method, url) {
      this._method = method
      this._url = url
    }
    send() {}
    getAllResponseHeaders() {
      return this._headers
    }
    addEventListener(type, fn) {
      if (!this._listeners.has(type)) this._listeners.set(type, new Set())
      this._listeners.get(type).add(fn)
    }
    fireLoad() {
      for (const fn of this._listeners.get("load") || []) fn.call(this)
    }
  }

  let blobCounter = 0
  const MockURL = class extends URL {
    static createObjectURL() {
      return `blob:https://example.test/ms-${++blobCounter}`
    }
  }

  const sandbox = {
    console,
    setTimeout: (fn) => {
      void fn
      return 1
    },
    clearTimeout: () => {},
    TextDecoder,
    TextEncoder,
    Uint8Array,
    ArrayBuffer,
    URL: MockURL,
    MediaSource: MockMediaSource,
    SourceBuffer: MockSourceBuffer,
    XMLHttpRequest: MockXHR,
    location: { href: "https://example.test/page", hostname: "example.test" },
    document: { getElementById: () => null },
    fetch: fetchImpl,
    postMessage(data) {
      posted.push(data)
    },
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, [])
      listeners.get(type).push(fn)
    },
  }
  sandbox.window = sandbox
  sandbox.globalThis = sandbox
  const ctx = vm.createContext(sandbox)

  vm.runInContext(fs.readFileSync(path.join(extDir, "content/mse_hook.js"), "utf8"), ctx)
  vm.runInContext(fs.readFileSync(path.join(extDir, "content/document.js"), "utf8"), ctx)

  const vmWindow = vm.runInContext("window", ctx)
  function dispatchMessage(data) {
    for (const fn of listeners.get("message") || []) {
      fn({ source: vmWindow, data })
    }
  }
  return { sandbox, posted, dispatchMessage, MockXHR, MockMediaSource }
}

describe("ADM Extension Performance & Memory Leak Guards", () => {
  it("never clones unbounded JSON/SSE fetch responses and cancels non-media text/plain streams after first chunk", async () => {
    let cloneCount = 0
    let cancelCount = 0
    let chunksPulled = 0

    const responses = new Map()
    const { sandbox, posted, dispatchMessage } = runMainWorldScripts(async (url) => responses.get(url))

    // 1. Ordinary JSON & SSE streams without matching rules -> ZERO resp.clone() calls
    for (const [url, ct] of [
      ["https://api.example.test/v1/chat/completions", "text/event-stream"],
      ["https://api.example.test/v1/feed.json", "application/json; charset=utf-8"],
      ["https://api.example.test/v1/huge.xml", "application/xml"],
    ]) {
      responses.set(url, {
        ok: true,
        status: 200,
        type: "basic",
        url,
        headers: new Headers({ "content-type": ct }),
        body: { getReader: () => ({ read: async () => ({ done: true }), cancel: async () => {} }) },
        clone() {
          cloneCount++
          return this
        },
      })
      await sandbox.fetch(url)
    }
    assert.equal(cloneCount, 0, "unmatched JSON/XML/SSE responses must never call resp.clone()")

    // 2. Non-media text/plain stream reads only the first chunk and immediately cancels the tee branch
    const plainUrl = "https://cdn.example.test/notes"
    responses.set(plainUrl, {
      ok: true,
      status: 200,
      type: "basic",
      url: plainUrl,
      headers: new Headers({ "content-type": "text/plain" }),
      body: {
        getReader() {
          return {
            async read() {
              chunksPulled++
              return { done: false, value: new TextEncoder().encode("ordinary plain text log line ".repeat(20)) }
            },
            async cancel() {
              cancelCount++
            },
          }
        },
      },
      clone() {
        cloneCount++
        return this
      },
    })
    await sandbox.fetch(plainUrl)
    await new Promise((r) => setTimeout(r, 15))
    assert.equal(cloneCount, 1)
    assert.equal(chunksPulled, 1, "non-media text/plain must abort after sniffing the first chunk")
    assert.equal(cancelCount, 1, "cloned ReadableStream reader must be cancelled immediately")

    // 3. Matching rule URL inspects JSON with bounded reading and emits __ADM_RULE_INSPECT__
    dispatchMessage({
      channel: "__ADM_SITE_RULES__",
      rules: [],
      captureRules: [
        {
          id: "test.rule",
          enabled: true,
          response_url_patterns: ["/api/video/detail"],
        },
      ],
    })
    const ruleUrl = "https://api.example.test/api/video/detail?id=1"
    let ruleCancels = 0
    responses.set(ruleUrl, {
      ok: true,
      status: 200,
      type: "basic",
      url: ruleUrl,
      headers: new Headers({ "content-type": "application/json" }),
      body: {
        getReader() {
          let sent = false
          return {
            async read() {
              if (sent) return { done: true }
              sent = true
              return { done: false, value: new TextEncoder().encode('{"video":"ok"}') }
            },
            async cancel() {
              ruleCancels++
            },
          }
        },
      },
      clone() {
        cloneCount++
        return this
      },
    })
    await sandbox.fetch(ruleUrl)
    await new Promise((r) => setTimeout(r, 15))
    assert.equal(ruleCancels, 1)
    assert.ok(posted.some((m) => m.channel === "__ADM_RULE_INSPECT__" && m.url === ruleUrl))
  })

  it("skips binary fetch clone when no MediaSource exists, caps MSE fingerprinting after binding, and avoids XHR listener leaks", async () => {
    let binClones = 0
    const sampleChunk = new Uint8Array(64)
    for (let i = 0; i < 64; i++) sampleChunk[i] = i + 1

    const { sandbox, posted, MockXHR, MockMediaSource } = runMainWorldScripts(async (url) => ({
      ok: true,
      status: 206,
      type: "basic",
      url,
      headers: new Headers({ "content-type": "video/mp4", "content-range": "bytes 0-63/4194304" }),
      body: {
        getReader() {
          return {
            async read() {
              return { done: false, value: sampleChunk }
            },
            async cancel() {},
          }
        },
      },
      clone() {
        binClones++
        return this
      },
    }))

    // Without any MediaSource on the page -> binary fetch never calls resp.clone()
    await sandbox.fetch("https://cdn.example.test/clip.mp4?range=0-63")
    assert.equal(binClones, 0, "binary media without MediaSource must not clone response streams")

    // Repeated range chunks of the same stream are deduplicated before postMessage
    const beforeCount = posted.filter((m) => m.channel === "__ADM_MEDIA_SNIFF__").length
    for (let i = 1; i <= 20; i++) {
      await sandbox.fetch(`https://cdn.example.test/clip.mp4?range=${i * 64}-${(i + 1) * 64 - 1}`)
    }
    const afterCount = posted.filter((m) => m.channel === "__ADM_MEDIA_SNIFF__").length
    assert.equal(afterCount, beforeCount, "duplicate range chunks of same stream must not spam postMessage")

    // Activate MediaSource, bind once via first chunk, then verify 20 subsequent chunks do ZERO clones
    const ms = new MockMediaSource()
    sandbox.URL.createObjectURL(ms)
    const sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"')
    await sandbox.fetch("https://cdn.example.test/mse_stream.m4s?range=0-63")
    await new Promise((r) => setTimeout(r, 15))
    assert.equal(binClones, 1)
    sb.appendBuffer(sampleChunk)
    assert.ok(posted.some((m) => m.channel === "__ADM_BLOB_BINDING__"))

    for (let i = 1; i <= 20; i++) {
      await sandbox.fetch(`https://cdn.example.test/mse_stream.m4s?range=${i * 64}-${(i + 1) * 64 - 1}`)
    }
    assert.equal(binClones, 1, "once MSE stream is bound, subsequent chunks must never call resp.clone()")

    // Reused XHR attaches exactly 1 shared load listener and never reads responseText on unmatched JSON
    const xhr = new MockXHR()
    xhr._headers = "content-type: application/json\r\n"
    xhr._rawText = '{"huge": true}'
    for (let i = 0; i < 5; i++) {
      xhr.open("GET", `https://api.example.test/poll?i=${i}`)
      xhr.send()
    }
    assert.equal(xhr._listeners.get("load").size, 1, "XHR must reuse a single shared load listener")
    xhr.responseURL = "https://api.example.test/poll?i=4"
    xhr.fireLoad()
    assert.equal(xhr._responseTextReads, 0, "unmatched JSON XHR must not decode responseText")
  })

  it("lazy-mounts ShadowPanel & SelectionBubble with zero observers on pages without media, and tears down on hide", () => {
    let createdHosts = 0
    let moObserved = 0
    let moDisconnected = 0
    let scrollAdds = 0
    let scrollRemoves = 0
    const rafQueue = []

    function makeElement(tag) {
      if (tag === "adm-download-panel" || tag === "adm-selection-bubble") createdHosts++
      const stub = {
        title: "",
        textContent: "",
        classList: { toggle() {}, add() {}, remove() {}, contains: () => false },
        addEventListener() {},
        appendChild() {},
      }
      return {
        tagName: tag.toUpperCase(),
        style: {},
        isConnected: false,
        classList: stub.classList,
        addEventListener() {},
        appendChild(child) {
          child.isConnected = true
          return child
        },
        attachShadow: () => ({ innerHTML: "", querySelector: () => stub }),
      }
    }

    const docEl = {
      appendChild(child) {
        child.isConnected = true
      },
    }
    const sandbox = {
      console,
      setTimeout: (fn) => {
        void fn
        return 1
      },
      clearTimeout() {},
      queueMicrotask,
      requestAnimationFrame(fn) {
        rafQueue.push(fn)
        return rafQueue.length
      },
      cancelAnimationFrame() {},
      MutationObserver: class {
        observe() {
          moObserved++
        }
        disconnect() {
          moDisconnected++
        }
      },
      innerWidth: 1280,
      innerHeight: 720,
      location: { href: "https://example.test/article", hostname: "example.test" },
      document: {
        title: "Plain Article",
        documentElement: docEl,
        body: {},
        fullscreenElement: null,
        activeElement: null,
        createElement: makeElement,
        getElementsByTagName: () => [],
        querySelectorAll() {
          throw new Error("empty page must never call querySelectorAll on init")
        },
        addEventListener() {},
        removeEventListener() {},
      },
      addEventListener(type) {
        if (type === "scroll") scrollAdds++
      },
      removeEventListener(type) {
        if (type === "scroll") scrollRemoves++
      },
      chrome: { i18n: { getMessage: () => "" }, runtime: { sendMessage: async () => ({}) } },
    }
    sandbox.window = sandbox
    sandbox.globalThis = sandbox
    const ctx = vm.createContext(sandbox)

    vm.runInContext(fs.readFileSync(path.join(extDir, "content/shadow_panel.js"), "utf8"), ctx)
    vm.runInContext(fs.readFileSync(path.join(extDir, "content/selection_bubble.js"), "utf8"), ctx)

    assert.equal(createdHosts, 0, "neither ShadowPanel nor SelectionBubble may mount Shadow DOM on idle pages")
    assert.equal(moObserved, 0, "MutationObserver must stay inactive until media or subtitles exist")
    assert.equal(scrollAdds, 0, "scroll listeners must stay inactive until media or subtitles exist")

    // Adding 120 media items stays bounded at <= 80 and coalesces into 1 rAF refresh
    const bar = sandbox.__adm_floating_bar__
    for (let i = 0; i < 120; i++) {
      bar.addMedia({ mediaUrl: `https://cdn.test/v${i}.mp4`, mediaKind: "mp4" })
    }
    assert.ok(bar.mediaItems.size <= 80, `expected bounded mediaItems <= 80, got ${bar.mediaItems.size}`)
    assert.equal(rafQueue.length, 1, "burst addMedia calls must coalesce into a single rAF")
    assert.equal(moObserved, 1)
    assert.equal(scrollAdds, 1)

    // Hiding disconnects observer and removes scroll listeners
    bar.hideForSession()
    assert.equal(moDisconnected, 1)
    assert.equal(scrollRemoves, 1)
  })

  it("evicts urlToBlob keys on BlobBindingTracker overflow and enforces PostRequestCache total memory budget with lazy base64", () => {
    // 1. BlobBindingTracker must evict urlToBlob entries along with blobToUrls
    const tracker = activeBinding.createBlobBindingTracker(8)
    for (let i = 0; i < 30; i++) {
      tracker.bind(`blob:https://site.test/b-${i}`, `https://cdn.test/video-${i}.mp4`)
    }
    assert.equal(tracker.getBlobForMediaUrl("https://cdn.test/video-0.mp4"), null)
    assert.equal(tracker.getBlobForMediaUrl("https://cdn.test/video-29.mp4"), "blob:https://site.test/b-29")

    // 2. PostRequestCache enforces aggregate memory budget (16 MiB) and skips ping/beacon POSTs
    const cache = new postCacheMod.PostRequestCache({ maxTotalBytes: 4 * 1024 * 1024 })
    const twoMb = new Uint8Array(2 * 1024 * 1024)
    twoMb[0] = 0x41
    cache.record({
      requestId: "r-ping",
      method: "POST",
      type: "ping",
      url: "https://telemetry.test/beacon",
      requestBody: { raw: [{ bytes: twoMb.buffer }] },
    })
    assert.equal(cache.order.size, 0, "ping/beacon POSTs must be ignored")

    for (let i = 0; i < 5; i++) {
      const buf = new Uint8Array(2 * 1024 * 1024)
      buf[0] = 65 + i
      cache.record({
        requestId: `r-${i}`,
        method: "POST",
        url: `https://api.test/up/${i}`,
        requestBody: { raw: [{ bytes: buf.buffer }] },
      })
    }
    assert.ok(cache.totalBytes <= 4 * 1024 * 1024, `expected totalBytes <= 4 MiB, got ${cache.totalBytes}`)
    assert.equal(cache.consume("https://api.test/up/0"), null, "oldest large POST must be evicted by budget")
    const latest = cache.consume("https://api.test/up/4")
    assert.ok(latest && latest.postBodyB64.startsWith("RQ"), "lazy base64 encoding must produce exact bytes on consume")
    assert.ok(cache.consume("https://api.test/up/3"), "second-newest entry within budget remains consumable")
    assert.equal(cache.totalBytes, 0)
  })

  it("caps tabMedia & bulkSessions growth, avoids no-op enrichment broadcasts, and pairs 80 streams fast", async () => {
    const tabMedia = new Map()
    for (let i = 0; i < 150; i++) {
      offerMod.mergeTabMediaEntry(tabMedia, 1, { mediaUrl: `https://cdn.test/m${i}.mp4`, mediaKind: "mp4" })
    }
    assert.ok(tabMedia.get(1).size <= offerMod.MAX_TAB_MEDIA_ENTRIES)

    const bulkSessions = new Map()
    const origChrome = globalThis.chrome
    globalThis.chrome = { runtime: { getURL: (p) => p }, tabs: { create() {} } }
    try {
      for (let i = 0; i < 35; i++) {
        offerMod.openBulkPickerWithLinks({ links: [{ url: `https://ex.test/${i}.zip` }] }, bulkSessions)
      }
      assert.ok(bulkSessions.size <= offerMod.MAX_BULK_SESSIONS)
    } finally {
      globalThis.chrome = origChrome
    }

    // No-op enrichment reply must NOT broadcast tab_media_detected or tab_media_enriched
    const broadcasts = []
    const noopRes = await captureBridge.enrichCaptureForTab(
      1,
      { pageUrl: "https://plain.test/watch", pageTitle: "Plain" },
      {
        mode: "ws",
        tabMedia,
        request: async () => ({ type: "capture_enriched", matched_plugin_ids: [] }),
      },
      { sendTabMessage: (id, payload) => broadcasts.push({ id, payload }) },
    )
    assert.equal(noopRes.ok, true)
    assert.equal(noopRes.noop, true)
    assert.equal(broadcasts.length, 0, "empty enrichment response must not broadcast messages to the tab")

    // Stream pairing across 80 entries (40 videos + 40 audios) runs cleanly & accurately
    const entries = []
    for (let i = 0; i < 40; i++) {
      entries.push({
        mediaUrl: `https://upos.bilivideo.com/upgcxcode/00/00/${100000 + i}-1-30080.m4s`,
        mediaKind: "mp4",
        mime: "video/mp4",
        pageUrl: "https://www.bilibili.com/video/BV1perf",
        detectedAt: 1000 + i * 10,
      })
      entries.push({
        mediaUrl: `https://upos.bilivideo.com/upgcxcode/00/00/${100000 + i}-1-30280.m4s`,
        mediaKind: "m4a",
        mime: "audio/mp4",
        pageUrl: "https://www.bilibili.com/video/BV1perf",
        detectedAt: 1005 + i * 10,
      })
    }
    const t0 = performance.now()
    streamPairing.pairTabMediaEntries(entries)
    const elapsedMs = performance.now() - t0
    assert.equal(entries[0].pairedAudioUrl, entries[1].mediaUrl)
    assert.equal(entries[78].pairedAudioUrl, entries[79].mediaUrl)
    assert.ok(elapsedMs < 100, `pairing 80 entries should be fast, took ${elapsedMs.toFixed(1)}ms`)
  })
})
