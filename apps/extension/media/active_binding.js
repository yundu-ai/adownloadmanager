// Active <video>/<audio> to real Media Stream URL binding engine (direct src + MSE blob fingerprint).
// Shared across content scripts, background bridge, and Node tests (zero site hardcoding).
;(function (root) {
  const HEX = Array.from({ length: 256 }, (_, i) => i.toString(16).padStart(2, "0"))

  function toHexPrefix(u8, offset, len) {
    const end = Math.min(u8.length, offset + len)
    if (end - offset < 16) return ""
    let out = ""
    for (let i = offset; i < end; i++) {
      out += HEX[u8[i]]
    }
    return out
  }

  function extractBufferFingerprints(input) {
    let u8 = null
    if (input instanceof Uint8Array) u8 = input
    else if (ArrayBuffer.isView(input)) u8 = new Uint8Array(input.buffer, input.byteOffset, input.byteLength)
    else if (input instanceof ArrayBuffer) u8 = new Uint8Array(input)
    if (!u8 || u8.length < 16) return []

    const fps = []
    const head = toHexPrefix(u8, 0, 32)
    if (head) fps.push(head)

    // Also fingerprint the first MP4 moov/moof/mdat box header within the first 4 KiB
    // in case a player slices init bytes before feeding SourceBuffer.appendBuffer().
    const scanLimit = Math.min(u8.length - 32, 4096)
    for (let i = 4; i < scanLimit; i++) {
      const b0 = u8[i],
        b1 = u8[i + 1],
        b2 = u8[i + 2],
        b3 = u8[i + 3]
      const isMoof = b0 === 0x6d && b1 === 0x6f && b2 === 0x6f && b3 === 0x66
      const isMoov = b0 === 0x6d && b1 === 0x6f && b2 === 0x6f && b3 === 0x76
      const isMdat = b0 === 0x6d && b1 === 0x64 && b2 === 0x61 && b3 === 0x74
      if (isMoof || isMoov || isMdat) {
        const boxFp = toHexPrefix(u8, Math.max(0, i - 4), 32)
        if (boxFp && !fps.includes(boxFp)) fps.push(boxFp)
        if (fps.length >= 3) break
      }
    }
    return fps
  }

  function normalizeMediaUrlKeys(rawUrl) {
    const clean = String(rawUrl || "").trim()
    if (!clean) return { exact: "", canonical: "", pathKey: "" }
    try {
      const u = new URL(clean)
      const pathKey = `${u.origin}${u.pathname}`.toLowerCase()
      for (const volatileKey of ["range", "rn", "rbuf", "bytestart", "byteend"]) {
        u.searchParams.delete(volatileKey)
      }
      const canonical = u.toString()
      return { exact: clean, canonical, pathKey }
    } catch {
      return { exact: clean, canonical: clean, pathKey: clean.split("?")[0].toLowerCase() }
    }
  }

  function urlsReferToSameStream(a, b) {
    if (!a || !b) return false
    if (a === b) return true
    const ka = normalizeMediaUrlKeys(a)
    const kb = normalizeMediaUrlKeys(b)
    if (ka.canonical && ka.canonical === kb.canonical) return true
    return Boolean(ka.pathKey && ka.pathKey === kb.pathKey && ka.pathKey.length > 24)
  }

  function createBlobBindingTracker(maxBlobs = 64) {
    const blobToUrls = new Map()
    const blobToKeys = new Map()
    const urlToBlob = new Map()
    const MAX_URLS_PER_BLOB = 64

    function evictBlob(blobKey) {
      blobToUrls.delete(blobKey)
      const indexed = blobToKeys.get(blobKey)
      if (indexed) {
        for (const k of indexed) {
          if (urlToBlob.get(k) === blobKey) urlToBlob.delete(k)
        }
        blobToKeys.delete(blobKey)
      }
    }

    function bind(blobUrl, mediaUrl) {
      const b = String(blobUrl || "").trim()
      const m = String(mediaUrl || "").trim()
      if (!b || !m) return false
      let set = blobToUrls.get(b)
      let keySet = blobToKeys.get(b)
      if (!set) {
        set = new Set()
        keySet = new Set()
        blobToUrls.set(b, set)
        blobToKeys.set(b, keySet)
        if (blobToUrls.size > maxBlobs) {
          const oldest = blobToUrls.keys().next().value
          evictBlob(oldest)
        }
      }
      const added = !set.has(m)
      if (added) {
        if (set.size >= MAX_URLS_PER_BLOB) {
          const oldestUrl = set.values().next().value
          set.delete(oldestUrl)
        }
        set.add(m)
      }
      const keys = normalizeMediaUrlKeys(m)
      urlToBlob.set(keys.exact, b)
      keySet.add(keys.exact)
      if (keys.canonical) {
        urlToBlob.set(keys.canonical, b)
        keySet.add(keys.canonical)
      }
      if (keys.pathKey && keys.pathKey.length > 24) {
        urlToBlob.set(keys.pathKey, b)
        keySet.add(keys.pathKey)
      }
      return added
    }

    function getBoundUrls(blobUrl) {
      const set = blobToUrls.get(String(blobUrl || "").trim())
      return set ? Array.from(set) : []
    }

    function getBlobForMediaUrl(mediaUrl) {
      const keys = normalizeMediaUrlKeys(mediaUrl)
      return urlToBlob.get(keys.exact) || urlToBlob.get(keys.canonical) || urlToBlob.get(keys.pathKey) || null
    }

    return { bind, getBoundUrls, getBlobForMediaUrl }
  }

  function collectDirectSrcUrls(activeEl) {
    if (!activeEl) return []
    const out = []
    function pushIfHttp(raw) {
      const s = String(raw || "").trim()
      if (/^https?:\/\//i.test(s) && !out.includes(s)) out.push(s)
    }
    pushIfHttp(activeEl.currentSrc)
    pushIfHttp(activeEl.src)
    if (typeof activeEl.querySelectorAll === "function") {
      try {
        for (const srcEl of activeEl.querySelectorAll("source[src]")) {
          pushIfHttp(srcEl.src || srcEl.getAttribute?.("src"))
        }
      } catch {}
    }
    return out
  }

  function resolveActiveBoundUrls(activeEl, tracker, entries) {
    const src = String(activeEl?.currentSrc || activeEl?.src || "").trim()
    const list = Array.from(entries || []).filter((e) => e && e.mediaUrl)

    if (src.startsWith("blob:") && tracker) {
      const boundRaw = tracker.getBoundUrls(src)
      const matched = []
      for (const e of list) {
        if (e.boundBlobUrl === src || boundRaw.some((u) => urlsReferToSameStream(u, e.mediaUrl))) {
          matched.push(e.mediaUrl)
        }
      }
      return { activeKey: src, activeBlobUrl: src, matchedUrls: matched }
    }

    const directUrls = collectDirectSrcUrls(activeEl)
    if (directUrls.length > 0) {
      const matched = []
      for (const e of list) {
        if (directUrls.some((u) => urlsReferToSameStream(u, e.mediaUrl))) {
          matched.push(e.mediaUrl)
        }
      }
      return { activeKey: directUrls[0], activeBlobUrl: null, matchedUrls: matched }
    }

    return { activeKey: "", activeBlobUrl: null, matchedUrls: [] }
  }

  function selectActiveStream(selectorItems, options = {}) {
    const items = Array.from(selectorItems || [])
    if (items.length === 0) return null

    const activeUrls = Array.isArray(options.activeBoundUrls) ? options.activeBoundUrls : []
    const preferredUrls = Array.isArray(options.preferredUrls) ? options.preferredUrls : []
    const userPickedUrl = options.userPickedUrl || null

    if (userPickedUrl) {
      const picked = items.find((s) => s.mediaUrl === userPickedUrl)
      if (picked && (activeUrls.length === 0 || activeUrls.includes(picked.mediaUrl))) {
        return picked
      }
    }

    if (activeUrls.length > 0) {
      const activeSet = new Set(activeUrls)
      const activeVideo = items.find((s) => activeSet.has(s.mediaUrl) && s.entry?.trackRole !== "audio_only")
      if (activeVideo) return activeVideo
      const activeAny = items.find((s) => activeSet.has(s.mediaUrl))
      if (activeAny) return activeAny
    }

    for (const pref of preferredUrls) {
      const hit = items.find((s) => urlsReferToSameStream(s.mediaUrl, pref))
      if (hit) return hit
    }

    // Fallback when active binding is not yet known: prefer the most recently detected non-audio stream
    // rather than staying stuck on the first SSR/historical stream from minutes ago.
    let newest = items[0]
    let newestTs = Number(newest.entry?.detectedAt) || 0
    for (const s of items) {
      if (s.entry?.trackRole === "audio_only" && newest.entry?.trackRole !== "audio_only") continue
      const ts = Number(s.entry?.detectedAt) || 0
      if (ts > newestTs || (newest.entry?.trackRole === "audio_only" && s.entry?.trackRole !== "audio_only")) {
        newest = s
        newestTs = ts
      }
    }
    return newest
  }

  const api = {
    extractBufferFingerprints,
    normalizeMediaUrlKeys,
    urlsReferToSameStream,
    createBlobBindingTracker,
    resolveActiveBoundUrls,
    selectActiveStream,
  }
  root.AdmActiveBinding = api
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
