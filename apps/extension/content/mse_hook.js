// Page MAIN-world non-destructive MSE MediaSource <-> real Media Stream URL binder.
// Matches fetch/XHR binary stream chunks to SourceBuffer.appendBuffer() via fast head/box
// fingerprints so multi-video SPA feeds always lock onto the actively playing <video>.
;(() => {
  if (window.__adm_mse_hook__) return
  const BLOB_BINDING_CHANNEL = "__ADM_BLOB_BINDING__"
  const MAX_FINGERPRINTS = 128
  const MAX_TRACKED_URLS = 128
  const MAX_EMITTED_PAIRS = 256
  const MAX_CHUNKS_PER_STREAM = 6
  const HEX = Array.from({ length: 256 }, (_, i) => i.toString(16).padStart(2, "0"))
  const VOLATILE_PARAM_RE = /[?&](?:range|rn|rbuf|bytestart|byteend)=/i

  const fpToMedia = new Map()
  const urlChunkHits = new Map()
  const boundUrls = new Set()
  const emittedBindings = new Set()
  const msToBlob = new WeakMap()
  const msPending = new WeakMap()
  const sbToMs = new WeakMap()
  const sbToMime = new WeakMap()
  const sbBoundVersion = new WeakMap()
  let hasMediaSource = false
  let fpVersion = 0

  function canonicalStreamKey(rawUrl) {
    const s = String(rawUrl || "").trim()
    if (!s || !VOLATILE_PARAM_RE.test(s)) return s
    try {
      const u = new URL(s)
      for (const k of ["range", "rn", "rbuf", "bytestart", "byteend"]) u.searchParams.delete(k)
      return u.toString()
    } catch {
      return s
    }
  }

  function addBoundedSet(set, val, limit) {
    if (set.has(val)) return false
    set.add(val)
    if (set.size > limit) set.delete(set.values().next().value)
    return true
  }

  function bufFingerprints(input) {
    const u8 =
      input instanceof Uint8Array
        ? input
        : ArrayBuffer.isView(input)
          ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength)
          : input instanceof ArrayBuffer
            ? new Uint8Array(input)
            : null
    if (!u8 || u8.length < 16) return []
    function hex(off) {
      const end = Math.min(u8.length, off + 32)
      if (end - off < 16) return ""
      let s = ""
      for (let i = off; i < end; i++) s += HEX[u8[i]]
      return s
    }
    const out = []
    const head = hex(0)
    if (head) out.push(head)
    const lim = Math.min(u8.length - 32, 4096)
    for (let i = 4; i < lim; i++) {
      if (
        u8[i] === 0x6d &&
        ((u8[i + 1] === 0x6f && u8[i + 2] === 0x6f && (u8[i + 3] === 0x66 || u8[i + 3] === 0x76)) ||
          (u8[i + 1] === 0x64 && u8[i + 2] === 0x61 && u8[i + 3] === 0x74))
      ) {
        const fp = hex(i - 4)
        if (fp && !out.includes(fp)) out.push(fp)
        if (out.length >= 3) break
      }
    }
    return out
  }

  function needsChunkFingerprint(url) {
    if (!hasMediaSource || !url) return false
    const key = canonicalStreamKey(url)
    if (boundUrls.has(key)) return false
    return (urlChunkHits.get(key) || 0) < MAX_CHUNKS_PER_STREAM
  }

  function recordChunk(url, ct, buf) {
    if (!hasMediaSource || !url || !buf) return
    const key = canonicalStreamKey(url)
    if (boundUrls.has(key)) return
    const hits = urlChunkHits.get(key) || 0
    if (hits >= MAX_CHUNKS_PER_STREAM) return
    const fps = bufFingerprints(buf)
    if (!fps.length) return
    urlChunkHits.set(key, hits + 1)
    if (urlChunkHits.size > MAX_TRACKED_URLS) urlChunkHits.delete(urlChunkHits.keys().next().value)
    for (const fp of fps) {
      fpToMedia.set(fp, { url, ct })
      if (fpToMedia.size > MAX_FINGERPRINTS) fpToMedia.delete(fpToMedia.keys().next().value)
    }
    fpVersion++
  }

  function emitBinding(blobUrl, mediaUrl, mime) {
    addBoundedSet(boundUrls, canonicalStreamKey(mediaUrl), MAX_TRACKED_URLS)
    if (!addBoundedSet(emittedBindings, `${blobUrl}\0${mediaUrl}`, MAX_EMITTED_PAIRS)) return
    try {
      window.postMessage({ channel: BLOB_BINDING_CHANNEL, blobUrl, mediaUrl, mime: mime || "" }, "*")
    } catch {}
  }

  if (typeof URL !== "undefined" && typeof URL.createObjectURL === "function") {
    const origCreate = URL.createObjectURL
    URL.createObjectURL = function (obj) {
      const blobUrl = origCreate.apply(this, arguments)
      try {
        if (typeof MediaSource !== "undefined" && obj instanceof MediaSource && blobUrl) {
          hasMediaSource = true
          msToBlob.set(obj, blobUrl)
          const pending = msPending.get(obj)
          if (pending) {
            for (const [mUrl, mime] of pending) emitBinding(blobUrl, mUrl, mime)
            msPending.delete(obj)
          }
        }
      } catch {}
      return blobUrl
    }
  }

  if (typeof MediaSource !== "undefined" && MediaSource.prototype?.addSourceBuffer) {
    const origAddSb = MediaSource.prototype.addSourceBuffer
    MediaSource.prototype.addSourceBuffer = function (mime) {
      const sb = origAddSb.apply(this, arguments)
      try {
        hasMediaSource = true
        sbToMs.set(sb, this)
        sbToMime.set(sb, String(mime || ""))
      } catch {}
      return sb
    }
  }

  if (typeof SourceBuffer !== "undefined" && SourceBuffer.prototype?.appendBuffer) {
    const origAppend = SourceBuffer.prototype.appendBuffer
    SourceBuffer.prototype.appendBuffer = function (data) {
      try {
        if (fpToMedia.size > 0 && data && sbBoundVersion.get(this) !== fpVersion) {
          const ms = sbToMs.get(this)
          if (ms) {
            for (const fp of bufFingerprints(data)) {
              const hit = fpToMedia.get(fp)
              if (!hit) continue
              const mime = sbToMime.get(this) || hit.ct
              const blobUrl = msToBlob.get(ms)
              if (blobUrl) emitBinding(blobUrl, hit.url, mime)
              else {
                let p = msPending.get(ms)
                if (!p) {
                  p = new Map()
                  msPending.set(ms, p)
                }
                if (p.size < 16) p.set(hit.url, mime)
              }
              sbBoundVersion.set(this, fpVersion)
              break
            }
          }
        }
      } catch {}
      return origAppend.apply(this, arguments)
    }
  }

  window.__adm_mse_hook__ = { recordChunk, needsChunkFingerprint }
})()
