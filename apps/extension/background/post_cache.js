// Short-lived in-memory cache of recent POST request bodies and headers captured via
// `chrome.webRequest.onBeforeRequest` + `onBeforeSendHeaders` so ADM can take over
// form-submitted and API POST downloads with exact method, headers, and multipart payloads.
;(function (root) {
  const DEFAULT_MAX_BODY_BYTES = 8 * 1024 * 1024 // 8 MiB per entry
  const DEFAULT_MAX_TOTAL_BYTES = 16 * 1024 * 1024 // 16 MiB aggregate memory budget
  const IGNORED_POST_TYPES = new Set([
    "ping",
    "csp_report",
    "image",
    "stylesheet",
    "script",
    "font",
    "websocket",
    "media",
  ])
  const SHARED_ENCODER = new TextEncoder()
  const PRESERVED_POST_HEADERS = {
    "content-type": "Content-Type",
    "x-csrf-token": "X-CSRF-Token",
    "x-xsrf-token": "X-XSRF-Token",
    "x-requested-with": "X-Requested-With",
    authorization: "Authorization",
    origin: "Origin",
    accept: "Accept",
  }

  function extractMultipartBoundary(contentType) {
    const raw = String(contentType || "")
    const m = raw.match(/;\s*boundary\s*=\s*(?:"([^"]+)"|([^;\s]+))/i)
    return (m && (m[1] || m[2]) ? (m[1] || m[2]).trim() : "") || null
  }

  function escapeMultipartName(name) {
    return String(name || "")
      .replace(/\r/g, "%0D")
      .replace(/\n/g, "%0A")
      .replace(/"/g, "%22")
  }

  function buildMultipartFormDataBody(formData, boundary) {
    const chunks = []
    for (const [key, rawValues] of Object.entries(formData || {})) {
      const values = Array.isArray(rawValues) ? rawValues : rawValues == null ? [] : [rawValues]
      const safeName = escapeMultipartName(key)
      for (const value of values) {
        const part =
          `--${boundary}\r\n` +
          `Content-Disposition: form-data; name="${safeName}"\r\n\r\n` +
          `${String(value ?? "")}\r\n`
        chunks.push(SHARED_ENCODER.encode(part))
      }
    }
    chunks.push(SHARED_ENCODER.encode(`--${boundary}--\r\n`))

    let totalLen = 0
    for (const c of chunks) totalLen += c.byteLength
    const merged = new Uint8Array(totalLen)
    let offset = 0
    for (const c of chunks) {
      merged.set(c, offset)
      offset += c.byteLength
    }
    return merged
  }

  function cloneFormData(formData) {
    const out = {}
    for (const [key, val] of Object.entries(formData || {})) {
      if (Array.isArray(val)) out[key] = val.map((v) => String(v ?? ""))
      else if (val != null) out[key] = [String(val)]
    }
    return out
  }

  function encodeRequestBody(requestBody, maxBodyBytes) {
    // Prefer exact raw bytes when available so multipart boundaries & binary file uploads stay intact.
    // Defer base64 encoding until consume() so 99%+ non-download POST traffic pays zero base64 CPU/memory.
    if (Array.isArray(requestBody.raw) && requestBody.raw.length > 0) {
      let totalLen = 0
      const parts = []
      for (const part of requestBody.raw) {
        if (part?.bytes) {
          const view = new Uint8Array(part.bytes)
          totalLen += view.byteLength
          if (totalLen > maxBodyBytes) return null
          parts.push(view)
        }
      }
      if (parts.length > 0) {
        const merged = new Uint8Array(totalLen)
        let offset = 0
        for (const p of parts) {
          merged.set(p, offset)
          offset += p.byteLength
        }
        return {
          rawBytes: merged,
          byteLength: totalLen,
          contentType: null,
          isFormEncoded: false,
          isMultipart: false,
          hasFormData: false,
          rawFormData: null,
        }
      }
    }

    if (requestBody.formData) {
      const cloned = cloneFormData(requestBody.formData)
      const params = new URLSearchParams()
      for (const [key, values] of Object.entries(cloned)) {
        for (const v of values) params.append(key, v)
      }
      const bytes = SHARED_ENCODER.encode(params.toString())
      if (bytes.byteLength > maxBodyBytes) return null
      return {
        rawBytes: bytes,
        byteLength: bytes.byteLength,
        contentType: "application/x-www-form-urlencoded",
        isFormEncoded: true,
        isMultipart: false,
        hasFormData: true,
        rawFormData: cloned,
      }
    }

    return null
  }

  function bytesToBase64(bytes) {
    const chunkSize = 0x8000
    let binary = ""
    for (let i = 0; i < bytes.length; i += chunkSize) {
      const slice = bytes.subarray(i, i + chunkSize)
      binary += String.fromCharCode.apply(null, slice)
    }
    return btoa(binary)
  }

  function toPublicEntry(entry) {
    const postBodyB64 = entry.rawBytes ? bytesToBase64(entry.rawBytes) : ""
    return {
      url: entry.url,
      requestId: entry.requestId,
      method: entry.method,
      postBodyB64,
      contentType: entry.contentType,
      headers: { ...entry.headers },
      isFormEncoded: entry.isFormEncoded,
      isMultipart: entry.isMultipart,
      ts: entry.ts,
    }
  }

  class PostRequestCache {
    constructor({
      ttlMs = 60_000,
      maxEntries = 100,
      maxBodyBytes = DEFAULT_MAX_BODY_BYTES,
      maxTotalBytes = DEFAULT_MAX_TOTAL_BYTES,
    } = {}) {
      this.ttlMs = ttlMs
      this.maxEntries = maxEntries
      this.maxBodyBytes = maxBodyBytes
      this.maxTotalBytes = maxTotalBytes
      this.totalBytes = 0
      this.byUrl = new Map() // url -> Entry[] (FIFO queue)
      this.byRequestId = new Map() // requestId -> Entry
      this.order = new Set() // insertion-ordered entries for O(1) eviction
      this._pruneTimer = null
    }

    _schedulePrune(now = Date.now()) {
      if (this._pruneTimer) return
      if (this.order.size === 0) return
      const oldest = this.order.values().next().value
      if (!oldest) return
      const delay = Math.max(50, oldest.ts + this.ttlMs - now + 50)
      this._pruneTimer = setTimeout(() => {
        this._pruneTimer = null
        this.prune(Date.now())
        if (this.order.size > 0) this._schedulePrune(Date.now())
      }, delay)
      if (typeof this._pruneTimer?.unref === "function") this._pruneTimer.unref()
    }

    _clearPruneTimerIfEmpty() {
      if (this.order.size === 0 && this._pruneTimer) {
        clearTimeout(this._pruneTimer)
        this._pruneTimer = null
      }
    }

    _removeEntry(entry) {
      if (!entry) return
      if (this.order.delete(entry)) {
        this.totalBytes = Math.max(0, this.totalBytes - (entry.byteLength || 0))
      }
      if (entry.requestId && this.byRequestId.get(entry.requestId) === entry) {
        this.byRequestId.delete(entry.requestId)
      }
      const queue = this.byUrl.get(entry.url)
      if (queue) {
        const idx = queue.indexOf(entry)
        if (idx >= 0) queue.splice(idx, 1)
        if (queue.length === 0) this.byUrl.delete(entry.url)
      }
      this._clearPruneTimerIfEmpty()
    }

    _enforceBudget() {
      while (this.order.size > this.maxEntries || (this.totalBytes > this.maxTotalBytes && this.order.size > 1)) {
        const oldest = this.order.values().next().value
        this._removeEntry(oldest)
      }
    }

    record(details) {
      if (!details || String(details.method || "").toUpperCase() !== "POST") return
      if (details.type && IGNORED_POST_TYPES.has(details.type)) return
      if (!details.url || !details.requestBody) return

      const encoded = encodeRequestBody(details.requestBody, this.maxBodyBytes)
      if (!encoded) return

      const now = Date.now()
      this.prune(now)

      const headers = {}
      if (encoded.contentType) {
        headers["Content-Type"] = encoded.contentType
      }

      const entry = {
        url: details.url,
        requestId: details.requestId || null,
        method: "POST",
        rawBytes: encoded.rawBytes,
        byteLength: encoded.byteLength,
        contentType: encoded.contentType,
        headers,
        isFormEncoded: encoded.isFormEncoded,
        isMultipart: encoded.isMultipart,
        hasFormData: encoded.hasFormData,
        rawFormData: encoded.rawFormData,
        ts: now,
      }

      if (entry.requestId && this.byRequestId.has(entry.requestId)) {
        this._removeEntry(this.byRequestId.get(entry.requestId))
      }

      let queue = this.byUrl.get(entry.url)
      if (!queue) {
        queue = []
        this.byUrl.set(entry.url, queue)
      }
      queue.push(entry)
      if (entry.requestId) {
        this.byRequestId.set(entry.requestId, entry)
      }
      this.order.add(entry)
      this.totalBytes += entry.byteLength

      this._enforceBudget()
      this._schedulePrune(now)
    }

    attachRequestHeaders(details) {
      if (!details?.requestId || !Array.isArray(details.requestHeaders)) return
      const entry = this.byRequestId.get(details.requestId)
      if (!entry) return

      let incomingContentType = null
      for (const h of details.requestHeaders) {
        const lower = String(h?.name || "")
          .trim()
          .toLowerCase()
        const canonical = PRESERVED_POST_HEADERS[lower]
        const value = h?.value != null ? String(h.value).trim() : ""
        if (!canonical || !value) continue
        if (lower === "content-type") {
          incomingContentType = value
        } else {
          entry.headers[canonical] = value
        }
      }

      if (!incomingContentType) return

      if (!entry.hasFormData) {
        entry.contentType = incomingContentType
        entry.headers["Content-Type"] = incomingContentType
        entry.isMultipart = /^multipart\/form-data\b/i.test(incomingContentType)
        return
      }

      if (/^multipart\/form-data\b/i.test(incomingContentType)) {
        let boundary = extractMultipartBoundary(incomingContentType)
        let effectiveCt = incomingContentType
        if (!boundary) {
          boundary = `----AdmFormBoundary${Math.random().toString(36).slice(2, 14)}`
          effectiveCt = `multipart/form-data; boundary=${boundary}`
        }
        const rebuilt = buildMultipartFormDataBody(entry.rawFormData, boundary)
        if (rebuilt.byteLength > this.maxBodyBytes) {
          this._removeEntry(entry)
          return
        }
        this.totalBytes = Math.max(0, this.totalBytes - (entry.byteLength || 0)) + rebuilt.byteLength
        entry.rawBytes = rebuilt
        entry.byteLength = rebuilt.byteLength
        entry.rawFormData = null
        entry.contentType = effectiveCt
        entry.headers["Content-Type"] = effectiveCt
        entry.isMultipart = true
        entry.isFormEncoded = false
        this._enforceBudget()
        return
      }

      if (/^application\/x-www-form-urlencoded\b/i.test(incomingContentType)) {
        entry.rawFormData = null
        entry.contentType = incomingContentType
        entry.headers["Content-Type"] = incomingContentType
      }
    }

    // Backwards-compatible alias
    attachContentType(details) {
      return this.attachRequestHeaders(details)
    }

    consume(url, finalUrl, requestId = null) {
      const now = Date.now()
      this.prune(now)

      if (requestId) {
        const exact = this.byRequestId.get(requestId)
        if (exact && now - exact.ts <= this.ttlMs) {
          this._removeEntry(exact)
          return toPublicEntry(exact)
        }
      }

      for (const candidate of [url, finalUrl]) {
        if (!candidate) continue
        const queue = this.byUrl.get(candidate)
        while (queue && queue.length > 0) {
          const entry = queue[0]
          this._removeEntry(entry)
          if (now - entry.ts <= this.ttlMs) {
            return toPublicEntry(entry)
          }
        }
      }
      return null
    }

    prune(now = Date.now()) {
      for (const entry of Array.from(this.order)) {
        if (now - entry.ts > this.ttlMs) {
          this._removeEntry(entry)
        } else {
          // `this.order` is insertion-ordered; once an entry is still fresh, all later entries are fresh too.
          break
        }
      }
      this._clearPruneTimerIfEmpty()
    }
  }

  root.PostRequestCache = PostRequestCache
  root.AdmPostCache = {
    DEFAULT_MAX_BODY_BYTES,
    DEFAULT_MAX_TOTAL_BYTES,
    PRESERVED_POST_HEADERS,
    buildMultipartFormDataBody,
    extractMultipartBoundary,
    PostRequestCache,
  }
  if (typeof module !== "undefined" && module.exports) {
    module.exports = root.AdmPostCache
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
