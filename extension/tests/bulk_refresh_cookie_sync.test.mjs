import assert from "node:assert/strict"
import fs from "node:fs"
import { createRequire } from "node:module"
import path from "node:path"
import { describe, it } from "node:test"
import { fileURLToPath } from "node:url"

const require = createRequire(import.meta.url)
const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")

const selectionBubble = require("../content/selection_bubble.js")
const bulk = require("../content/bulk_capture.js")
const refreshMod = require("../background/refresh_session.js")
const postCacheMod = require("../background/post_cache.js")
const offerMod = require("../background/offer_manager.js")

function makeMemoryStorage() {
  const store = new Map()
  return {
    store,
    async get(keys) {
      if (typeof keys === "string") return store.has(keys) ? { [keys]: store.get(keys) } : {}
      const out = Array.isArray(keys) ? {} : { ...keys }
      for (const k of Array.isArray(keys) ? keys : Object.keys(out)) {
        if (store.has(k)) out[k] = store.get(k)
      }
      return out
    },
    async set(obj) {
      for (const [k, v] of Object.entries(obj || {})) store.set(k, JSON.parse(JSON.stringify(v)))
    },
    async remove(keys) {
      for (const k of Array.isArray(keys) ? keys : [keys]) store.delete(k)
    },
  }
}

describe("ADM Extension Ticket 12: Selection Bubble, Bulk Probes, Refresh Session, POST Cache & Grabber Cookie Sync", () => {
  it("evaluates selection bubble threshold, show_selection_bubble toggle, and viewport clamping", () => {
    const oneLink = [{ url: "https://ex.test/a.zip", filename: "a.zip" }]
    const twoLinks = [
      { url: "https://ex.test/a.zip", filename: "a.zip" },
      { url: "https://ex.test/b.zip", filename: "b.zip" },
    ]
    assert.equal(
      selectionBubble.shouldShowSelectionBubble({ links: [], mediaPanelSettings: { show_selection_bubble: true } }),
      false,
    )
    assert.equal(
      selectionBubble.shouldShowSelectionBubble({
        links: oneLink,
        mediaPanelSettings: { show_selection_bubble: true },
      }),
      false,
    )
    assert.equal(
      selectionBubble.shouldShowSelectionBubble({
        links: twoLinks,
        mediaPanelSettings: { show_selection_bubble: true },
      }),
      true,
    )
    assert.equal(
      selectionBubble.shouldShowSelectionBubble({
        links: twoLinks,
        mediaPanelSettings: { show_selection_bubble: false },
      }),
      false,
    )
    assert.equal(
      selectionBubble.shouldShowSelectionBubble({
        links: twoLinks,
        mediaPanelSettings: { show_selection_bubble: true },
        dismissed: true,
      }),
      false,
    )

    // Viewport clamping near bottom-right corner flips above selection and clamps left
    const pos = selectionBubble.computeBubblePosition(
      { left: 1180, top: 690, right: 1270, bottom: 715, width: 90, height: 25 },
      { width: 1280, height: 720 },
      { width: 240, height: 36 },
      8,
    )
    assert.ok(pos.left >= 8 && pos.left <= 1280 - 240 - 8, `left out of bounds: ${pos.left}`)
    assert.ok(pos.top >= 8 && pos.top < 690, `expected flip above selection, got top=${pos.top}`)
    assert.equal(selectionBubble.formatBubbleLabel(4, "Download {count} links with ADM"), "Download 4 links with ADM")
  })

  it("filters bulk links with wildcards, hideWebPages toggle, HEAD size parsing, and bounded concurrency", async () => {
    const links = bulk.extractLinksFromEntries(
      [
        { href: "https://cdn.site.test/docs/manual_v1.pdf", text: "Manual" },
        { href: "https://cdn.site.test/anime/show_ep01.mkv", text: "Ep 1" },
        { href: "https://cdn.site.test/anime/show_ep02.mkv", text: "Ep 2" },
        { href: "https://cdn.site.test/anime/show_ep12.mkv", text: "Ep 12" },
        { href: "https://cdn.site.test/img_banner.png", text: "Banner", kind: "image" },
        { href: "https://site.test/about.html", text: "About" },
        { href: "https://site.test/index.php?page=2", text: "Next" },
        { href: "https://site.test/docs/getting-started", text: "Docs" },
        { href: "https://site.test/stream/video-feed", text: "", kind: "video" },
      ],
      "https://site.test/",
    )

    assert.equal(bulk.filterLinks, bulk.filterCapturedLinks)
    assert.deepEqual(
      bulk.filterLinks(links, { pattern: "*.pdf" }).map((l) => l.filename),
      ["manual_v1.pdf"],
    )
    assert.deepEqual(
      bulk.filterLinks(links, { pattern: "*ep0?*" }).map((l) => l.filename),
      ["show_ep01.mkv", "show_ep02.mkv"],
    )
    assert.deepEqual(
      bulk.filterLinks(links, { pattern: "https://cdn.*/img*" }).map((l) => l.filename),
      ["img_banner.png"],
    )

    const nonPages = bulk.filterLinks(links, { hideWebPages: true })
    assert.equal(
      nonPages.some((l) => l.url.includes("about.html")),
      false,
    )
    assert.equal(
      nonPages.some((l) => l.url.includes("index.php")),
      false,
    )
    assert.equal(
      nonPages.some((l) => l.url.includes("getting-started")),
      false,
    )
    assert.equal(
      nonPages.some((l) => l.filename === "manual_v1.pdf"),
      true,
    )
    assert.equal(
      nonPages.some((l) => l.url.includes("video-feed")),
      true,
    )

    assert.equal(bulk.parseRemoteSizeFromHeaders({ "content-length": "13002342" }), 13002342)
    assert.equal(
      bulk.parseRemoteSizeFromHeaders({ "content-range": "bytes 0-0/13002342", "content-length": "1" }),
      13002342,
    )
    assert.equal(bulk.parseRemoteSizeFromHeaders(new Headers({ "Content-Length": "4096" })), 4096)
    assert.equal(bulk.parseRemoteSizeFromHeaders({}), null)

    assert.equal(bulk.formatFileSize(null), "—")
    assert.equal(bulk.formatFileSize(512), "512 B")
    assert.equal(bulk.formatFileSize(12.4 * 1024 * 1024), "12.4 MB")
    assert.equal(bulk.formatFileSize(2.5 * 1024 * 1024 * 1024), "2.50 GB")

    // HEAD probe with 405 -> Range bytes=0-0 fallback
    const probed = await bulk.probeSingleUrlSize("https://cdn.site.test/archive.zip", {
      fetchImpl: async (_url, opts) => {
        if (opts.method === "HEAD") return { ok: false, status: 405, headers: new Headers() }
        return { ok: true, status: 206, headers: new Headers({ "Content-Range": "bytes 0-0/9876543" }) }
      },
    })
    assert.equal(probed, 9876543)

    let active = 0
    let maxSeen = 0
    const urls = Array.from({ length: 10 }, (_, i) => `https://cdn.site.test/f${i}.bin`)
    const result = await bulk.probeUrlsWithConcurrency(
      urls,
      async (u) => {
        active += 1
        maxSeen = Math.max(maxSeen, active)
        await new Promise((r) => setTimeout(r, 8))
        active -= 1
        return u.length * 1000
      },
      3,
    )
    assert.ok(maxSeen <= 3 && maxSeen >= 2, `expected bounded concurrency <=3, got ${maxSeen}`)
    assert.equal(result[urls[0]], urls[0].length * 1000)
  })

  it("persists AddressRefreshSessionStore across SW restarts, validates host/eTLD+1, and supports mp4/webm + POST", async () => {
    let now = 1_700_000_000_000
    const sessionStorage = makeMemoryStorage()
    const localStorage = makeMemoryStorage()

    const store1 = new refreshMod.AddressRefreshSessionStore({
      storageArea: sessionStorage,
      fallbackStorageArea: localStorage,
      ttlMs: 60_000,
      nowFn: () => now,
    })
    const started = await store1.start(
      {
        task_id: "task-42",
        task_kind: "file",
        referer: "https://drive.example.co.uk/files/42",
        filename: "archive.zip",
      },
      "https://dl.example.co.uk/old/archive.zip",
    )
    assert.equal(started.expectedHost, "drive.example.co.uk")

    // Simulate MV3 Service Worker sleep & cold wake in brand-new instance #2
    const store2 = new refreshMod.AddressRefreshSessionStore({
      storageArea: sessionStorage,
      fallbackStorageArea: localStorage,
      ttlMs: 60_000,
      nowFn: () => now,
    })
    const hydrated = await store2.getActive()
    assert.equal(hydrated.taskId, "task-42")
    assert.equal(hydrated.expectedHost, "drive.example.co.uk")

    // Same registrable eTLD+1 or same-site referer tab -> accepted; unrelated cross-site -> rejected
    assert.equal(
      refreshMod.matchesRefreshCapture(
        hydrated,
        "https://cdn.example.co.uk/signed/archive.zip?exp=99",
        null,
        null,
        now,
      ),
      true,
    )
    assert.equal(
      refreshMod.matchesRefreshCapture(
        hydrated,
        "https://d111.cloudfront.net/signed/archive.zip",
        "https://drive.example.co.uk/files/42",
        null,
        now,
      ),
      true,
    )
    assert.equal(
      refreshMod.matchesRefreshCapture(
        hydrated,
        "https://unrelated.org/other.zip",
        "https://unrelated.org/downloads",
        null,
        now,
      ),
      false,
    )
    assert.equal(
      refreshMod.matchesRefreshCapture(
        hydrated,
        "https://evil-example.co.uk/phish.zip",
        "https://evil-example.co.uk/",
        null,
        now,
      ),
      false,
    )

    // Expiry clears persisted session automatically
    now += 61_000
    assert.equal(await store2.getActive(), null)
    assert.equal(sessionStorage.store.size, 0)

    // Fallback to storage.local when storage.session is unavailable + fallback expectedHost from task URL
    const fallbackStore = new refreshMod.AddressRefreshSessionStore({
      storageArea: null,
      fallbackStorageArea: localStorage,
      ttlMs: 60_000,
      nowFn: () => now,
    })
    const mediaSess = await fallbackStore.start(
      { task_id: "media-7", task_kind: "media", referer: null, filename: "clip.mp4" },
      "https://video.streamhost.net/v1/clip.mp4",
    )
    assert.equal(mediaSess.expectedHost, "video.streamhost.net")
    assert.equal(localStorage.store.size, 1)

    // Direct mp4 & webm media refresh supported in addition to hls/dash
    assert.equal(
      refreshMod.matchesRefreshCapture(
        mediaSess,
        "https://edge.streamhost.net/v2/clip.mp4",
        "https://video.streamhost.net/watch",
        "mp4",
        now,
      ),
      true,
    )
    assert.equal(
      refreshMod.matchesRefreshCapture(
        mediaSess,
        "https://edge.streamhost.net/v2/clip.webm",
        "https://video.streamhost.net/watch",
        "webm",
        now,
      ),
      true,
    )
    assert.equal(
      refreshMod.matchesRefreshCapture(
        mediaSess,
        "https://othervideo.org/v2/clip.mp4",
        "https://othervideo.org/watch",
        "mp4",
        now,
      ),
      false,
    )

    // Forward captured POST body & headers on file refresh
    const refreshPayload = refreshMod.buildRefreshCompletionPayload(started, {
      newUrl: "https://cdn.example.co.uk/dl",
      referer: "https://drive.example.co.uk/files/42",
      cookies: "sid=fresh",
      userAgent: "ADMTest/1.0",
      postEntry: {
        method: "POST",
        postBodyB64: "Zm9vPWJhcg==",
        contentType: "application/x-www-form-urlencoded",
        headers: { "Content-Type": "application/x-www-form-urlencoded", "X-CSRF-Token": "tok-999" },
      },
    })
    assert.equal(refreshPayload.type, "complete_address_refresh")
    assert.equal(refreshPayload.task_id, "task-42")
    assert.equal(refreshPayload.method, "POST")
    assert.equal(refreshPayload.post_body_b64, "Zm9vPWJhcg==")
    assert.equal(refreshPayload.headers["X-CSRF-Token"], "tok-999")
  })

  it("hardens PostRequestCache: 8 MiB cap, preserved headers, multipart reconstruction, and FIFO concurrency", () => {
    const cache = new postCacheMod.PostRequestCache()
    assert.equal(cache.maxBodyBytes, 8 * 1024 * 1024)

    // 1. Accepts 3 MiB payload (> old 2 MiB limit) and rejects > 8 MiB payload
    const threeMb = new Uint8Array(3 * 1024 * 1024)
    threeMb[0] = 65
    cache.record({
      requestId: "req-big",
      method: "POST",
      url: "https://api.example.com/big",
      requestBody: { raw: [{ bytes: threeMb.buffer }] },
    })
    assert.ok(cache.consume("https://api.example.com/big")?.postBodyB64.length > 0)

    const nineMb = new Uint8Array(9 * 1024 * 1024)
    cache.record({
      requestId: "req-too-big",
      method: "POST",
      url: "https://api.example.com/huge",
      requestBody: { raw: [{ bytes: nineMb.buffer }] },
    })
    assert.equal(cache.consume("https://api.example.com/huge"), null)

    // 2. Preserves raw multipart/form-data verbatim + allowlisted security headers
    const rawMultipart =
      '------RawBound\r\nContent-Disposition: form-data; name="file"; filename="a.txt"\r\nContent-Type: text/plain\r\n\r\nhello\r\n------RawBound--\r\n'
    cache.record({
      requestId: "req-raw-mp",
      method: "POST",
      url: "https://api.example.com/upload",
      requestBody: { raw: [{ bytes: new TextEncoder().encode(rawMultipart).buffer }] },
    })
    cache.attachRequestHeaders({
      requestId: "req-raw-mp",
      requestHeaders: [
        { name: "Content-Type", value: "multipart/form-data; boundary=----RawBound" },
        { name: "X-CSRF-Token", value: "csrf-123" },
        { name: "X-XSRF-Token", value: "xsrf-456" },
        { name: "X-Requested-With", value: "XMLHttpRequest" },
        { name: "Authorization", value: "Bearer secret-jwt" },
        { name: "Origin", value: "https://app.example.com" },
        { name: "Accept", value: "application/octet-stream" },
        { name: "Sec-Fetch-Site", value: "same-origin" },
      ],
    })
    const rawEntry = cache.consume("https://api.example.com/upload")
    assert.equal(Buffer.from(rawEntry.postBodyB64, "base64").toString("utf8"), rawMultipart)
    assert.equal(rawEntry.contentType, "multipart/form-data; boundary=----RawBound")
    assert.equal(rawEntry.headers["X-CSRF-Token"], "csrf-123")
    assert.equal(rawEntry.headers["X-XSRF-Token"], "xsrf-456")
    assert.equal(rawEntry.headers["X-Requested-With"], "XMLHttpRequest")
    assert.equal(rawEntry.headers["Authorization"], "Bearer secret-jwt")
    assert.equal(rawEntry.headers["Origin"], "https://app.example.com")
    assert.equal(rawEntry.headers["Accept"], "application/octet-stream")
    assert.equal("Sec-Fetch-Site" in rawEntry.headers, false)

    // 3. Reconstructs valid multipart/form-data when browser supplies formData + multipart Content-Type
    cache.record({
      requestId: "req-fd-mp",
      method: "POST",
      url: "https://api.example.com/export",
      requestBody: { formData: { report_id: ["42"], format: ["csv", "zip"] } },
    })
    cache.attachRequestHeaders({
      requestId: "req-fd-mp",
      requestHeaders: [
        { name: "Content-Type", value: "multipart/form-data; boundary=----FormBound99" },
        { name: "X-CSRF-Token", value: "tok-mp" },
      ],
    })
    const fdMpEntry = cache.consume("https://api.example.com/export")
    const decodedMp = Buffer.from(fdMpEntry.postBodyB64, "base64").toString("utf8")
    assert.equal(fdMpEntry.contentType, "multipart/form-data; boundary=----FormBound99")
    assert.equal(fdMpEntry.headers["X-CSRF-Token"], "tok-mp")
    assert.ok(decodedMp.includes('------FormBound99\r\nContent-Disposition: form-data; name="report_id"\r\n\r\n42\r\n'))
    assert.ok(decodedMp.includes('name="format"\r\n\r\ncsv\r\n'))
    assert.ok(decodedMp.includes('name="format"\r\n\r\nzip\r\n'))
    assert.ok(decodedMp.endsWith("------FormBound99--\r\n"))

    // 4. Keeps application/x-www-form-urlencoded when request is urlencoded, while still keeping headers
    cache.record({
      requestId: "req-fd-url",
      method: "POST",
      url: "https://api.example.com/download-form",
      requestBody: { formData: { token: ["abc 123"] } },
    })
    cache.attachRequestHeaders({
      requestId: "req-fd-url",
      requestHeaders: [
        { name: "Content-Type", value: "application/x-www-form-urlencoded" },
        { name: "Origin", value: "https://portal.example.com" },
      ],
    })
    const fdUrlEntry = cache.consume("https://api.example.com/download-form")
    assert.equal(fdUrlEntry.contentType, "application/x-www-form-urlencoded")
    assert.equal(Buffer.from(fdUrlEntry.postBodyB64, "base64").toString("utf8"), "token=abc+123")
    assert.equal(fdUrlEntry.headers["Origin"], "https://portal.example.com")

    // 5. Concurrent same-URL POSTs preserve FIFO order without clobbering each other
    cache.record({
      requestId: "req-c1",
      method: "POST",
      url: "https://api.example.com/same",
      requestBody: { formData: { id: ["first"] } },
    })
    cache.record({
      requestId: "req-c2",
      method: "POST",
      url: "https://api.example.com/same",
      requestBody: { formData: { id: ["second"] } },
    })
    cache.attachRequestHeaders({ requestId: "req-c1", requestHeaders: [{ name: "X-CSRF-Token", value: "tok-1" }] })
    cache.attachRequestHeaders({ requestId: "req-c2", requestHeaders: [{ name: "X-CSRF-Token", value: "tok-2" }] })

    const first = cache.consume("https://api.example.com/same")
    const second = cache.consume("https://api.example.com/same")
    assert.equal(Buffer.from(first.postBodyB64, "base64").toString("utf8"), "id=first")
    assert.equal(first.headers["X-CSRF-Token"], "tok-1")
    assert.equal(Buffer.from(second.postBodyB64, "base64").toString("utf8"), "id=second")
    assert.equal(second.headers["X-CSRF-Token"], "tok-2")
    assert.equal(cache.consume("https://api.example.com/same"), null)

    // 6. buildOfferDownloadPayload forwards all preserved POST headers
    const offerPayload = offerMod.buildOfferDownloadPayload(
      { id: 9, url: "https://api.example.com/upload", filename: "out.zip", fileSize: 100 },
      { cookies: "s=1", proxyOverride: null, postEntry: rawEntry, userAgent: "UA" },
    )
    assert.equal(offerPayload.headers["X-CSRF-Token"], "csrf-123")
    assert.equal(offerPayload.headers["Authorization"], "Bearer secret-jwt")
    assert.equal(offerPayload.headers["Content-Type"], "multipart/form-data; boundary=----RawBound")
  })

  it("formats sync_grabber_cookie envelope, passes cookieStoreId, and wires manifests/build cleanly", async () => {
    const env = offerMod.buildSyncGrabberCookieEnvelope(
      "https://members.example.com/gallery",
      "session=xyz; theme=dark",
    )
    assert.deepEqual(env, {
      type: "sync_grabber_cookie",
      project_id: null,
      site_url: "https://members.example.com/gallery",
      cookie_header: "session=xyz; theme=dark",
    })
    assert.equal(
      offerMod.buildSyncGrabberCookieEnvelope("https://members.example.com/gallery", "session=xyz", "proj-99")
        .project_id,
      "proj-99",
    )
    assert.equal(offerMod.buildSyncGrabberCookieEnvelope("chrome://settings", "a=1"), null)
    assert.equal(offerMod.buildSyncGrabberCookieEnvelope("https://members.example.com/", "  "), null)

    let receivedQuery = null
    const mockCookiesApi = {
      async getAll(q) {
        receivedQuery = q
        return [
          { name: "sid", value: "abc" },
          { name: "csrf", value: "def" },
        ]
      },
    }
    const header = await offerMod.collectBrowserCookies(
      "https://members.example.com/gallery",
      "firefox-container-2",
      mockCookiesApi,
    )
    assert.equal(header, "sid=abc; csrf=def")
    assert.deepEqual(receivedQuery, { url: "https://members.example.com/gallery", storeId: "firefox-container-2" })

    let sentBody = null
    const okRes = await offerMod.syncGrabberCookieForTab(
      { url: "https://members.example.com/gallery", cookieStoreId: "firefox-container-2" },
      async (body) => {
        sentBody = body
        return { type: "ack", ok: true, message: "synced" }
      },
      { mode: "ws", cookiesApi: mockCookiesApi },
    )
    assert.equal(okRes.ok, true)
    assert.equal(okRes.host, "members.example.com")
    assert.equal(sentBody.type, "sync_grabber_cookie")
    assert.equal(sentBody.cookie_header, "sid=abc; csrf=def")

    const discRes = await offerMod.syncGrabberCookieForTab(
      { url: "https://members.example.com/gallery" },
      async () => ({ type: "ack", ok: true }),
      { mode: "disconnected", cookiesApi: mockCookiesApi },
    )
    assert.equal(discRes.ok, false)
    assert.equal(discRes.errorCode, "disconnected")

    const chromeMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.json"), "utf8"))
    const ffMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.firefox.json"), "utf8"))
    const buildSrc = fs.readFileSync(path.join(extDir, "build.mjs"), "utf8")
    const bgSrc = fs.readFileSync(path.join(extDir, "background", "index.js"), "utf8")
    const popupSrc = fs.readFileSync(path.join(extDir, "ui", "popup.js"), "utf8")

    assert.ok(chromeMf.content_scripts[0].js.includes("content/selection_bubble.js"))
    assert.ok(ffMf.content_scripts[0].js.includes("content/selection_bubble.js"))
    assert.deepEqual(chromeMf.content_scripts[0].js, ffMf.content_scripts[0].js)
    assert.ok(ffMf.background.scripts.includes("background/refresh_session.js"))
    assert.ok(bgSrc.includes('"/background/refresh_session.js"'))
    assert.ok(/\[\s*"requestHeaders",\s*"extraHeaders",?\s*\]/.test(bgSrc))
    assert.ok(/\[\s*"requestHeaders",?\s*\]/.test(bgSrc))
    assert.equal(popupSrc.includes("innerHTML"), false, "popup.js must use safe DOM nodes instead of innerHTML")
    assert.ok(buildSrc.includes('"content/selection_bubble.js"'))
    assert.ok(buildSrc.includes('"background/refresh_session.js"'))
  })
})
