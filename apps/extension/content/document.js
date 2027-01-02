// Page MAIN-world non-destructive media sniffer.
// Discovers Media Streams (HLS/DASH + Live hints), standalone audio/video, external subtitles (SRT/VTT),
// and hot-pushed declarative JSON Site Rules without breaking playback.
;(() => {
  function parseRawResponseHeaders(raw) {
    const headers = Object.create(null)
    const text = String(raw || "")
    let start = 0
    while (start < text.length) {
      let end = text.indexOf("\n", start)
      if (end < 0) end = text.length
      const lineEnd = end > start && text.charCodeAt(end - 1) === 13 ? end - 1 : end
      const colon = text.indexOf(":", start)
      if (colon > start && colon < lineEnd) {
        const name = text.slice(start, colon).trim().toLowerCase()
        if (name && headers[name] === undefined) {
          headers[name] = text.slice(colon + 1, lineEnd).trim()
        }
      }
      start = end + 1
    }
    return headers
  }

  if (typeof module !== "undefined" && module.exports) {
    module.exports = { parseRawResponseHeaders, detectSupportedVideoPage, projectRecord }
  }
  if (typeof window === "undefined" || window.__adm_doc_hooked__) return
  window.__adm_doc_hooked__ = true

  const SNIFF_CHANNEL = "__ADM_MEDIA_SNIFF__"
  const RULES_CHANNEL = "__ADM_SITE_RULES__"
  const SNAPSHOT_CHANNEL = "__ADM_CAPTURE_SNAPSHOT__"
  const FORBIDDEN_GLOBALS = new Set(["__proto__", "prototype", "constructor"])
  const DEFAULT_EXTS = ["mp4", "mkv", "webm", "flv", "ts", "mp3", "aac", "m4a", "flac", "srt", "vtt"]
  const MAX_MANIFEST_TEXT_BYTES = 256 * 1024
  const MAX_RULE_TEXT_BYTES = 200_000
  const MAX_RULE_CONTENT_LENGTH = 2 * 1024 * 1024
  const MAX_PLAINTEXT_CONTENT_LENGTH = 512 * 1024
  const PLAINTEXT_SNIFF_BYTES = 4096
  const MAX_NOTIFIED_MEDIA = 128
  const MAX_STRUCTURED_URLS = 256
  const VOLATILE_PARAM_RE = /[?&](?:range|rn|rbuf|bytestart|byteend)=/i
  const EXPLICIT_MEDIA_EXT_RE = /\.(m3u8|mpd|vtt|srt|ass|ssa|ttml|dfxp)(\?|#|$)/i
  const BINARY_MEDIA_URL_RE =
    /\.m4s(\?|#|$)|\/media-(?:video|audio)-|\/videoplayback\?|DASH_AUDIO|DASH_\d+|[?&]mime_type=(?:video|audio)_/i
  const NON_MEDIA_CT_RE = /^(?:text\/html|text\/css|image\/|font\/|application\/javascript|text\/javascript)/i
  const STREAMING_CT_RE = /^(?:text\/event-stream|multipart\/x-mixed-replace)/i
  const RULE_INSPECT_CT_RE = /(?:application\/json|\+json|text\/plain|application\/xml|text\/xml|\+xml)/i
  const PLAINTEXT_SKIP_URL_RE = /\/(?:log|logs|beacon|metrics|collect|telemetry|analytics|ping|heartbeat)(?:[/?#]|$)/i

  let activeSiteRules = []
  let activeCaptureRules = []
  let mediaPanelConfig = { custom_extensions: DEFAULT_EXTS, min_size_kb: 512 }
  let configuredExtSet = new Set(DEFAULT_EXTS)
  let configuredExtWildcard = false
  let compiledRuleMatchers = []
  let hasUnscopedRule = false
  let hasYoutubeTimedtextRule = false
  let declaredGlobalRoots = []
  let initialCaptionsTimer = null
  let snapshotTimer = null
  let lastSnapshotSig = ""
  const notifiedMedia = new Map()
  const emittedStructuredUrls = new Set()

  function canonicalMediaKey(rawUrl) {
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

  function rebuildCompiledRules() {
    const all = [...activeCaptureRules, ...activeSiteRules].filter((r) => r && r.enabled !== false)
    const matchers = []
    const seenPatterns = new Set()
    const roots = new Set()
    let unscoped = false
    let ytTimedtext = false

    for (const rule of all) {
      if (String(rule.subtitle_protocol || "") === "youtube_timedtext") ytTimedtext = true
      const pats = [...(rule.response_url_patterns || []), ...(rule.subtitle_url_patterns || [])]
      if (rule.fields && typeof rule.fields === "object") {
        for (const sources of Object.values(rule.fields)) {
          for (const src of Array.isArray(sources) ? sources : []) {
            if (src?.kind === "response_json" && Array.isArray(src.url_patterns)) {
              pats.push(...src.url_patterns)
            } else if (src?.kind === "global" && src.path) {
              const head = String(src.path).replace(/\[.*$/, "").split(".")[0].trim()
              if (head && !FORBIDDEN_GLOBALS.has(head)) roots.add(head)
            }
          }
        }
      }
      if (
        pats.length === 0 &&
        ((rule.media_json_paths && rule.media_json_paths.length > 0) ||
          (rule.media_regexes && rule.media_regexes.length > 0) ||
          (rule.subtitle_json_paths && rule.subtitle_json_paths.length > 0) ||
          (rule.subtitle_regexes && rule.subtitle_regexes.length > 0))
      ) {
        unscoped = true
      }
      for (const raw of pats) {
        const p = String(raw || "").trim()
        if (!p || seenPatterns.has(p)) continue
        seenPatterns.add(p)
        try {
          matchers.push({ re: new RegExp(p, "i"), substr: null })
        } catch {
          matchers.push({ re: null, substr: p.toLowerCase() })
        }
      }
    }

    compiledRuleMatchers = matchers
    hasUnscopedRule = unscoped
    hasYoutubeTimedtextRule = ytTimedtext
    declaredGlobalRoots = Array.from(roots)
  }

  function rebuildExtConfig() {
    const list = Array.isArray(mediaPanelConfig?.custom_extensions) ? mediaPanelConfig.custom_extensions : DEFAULT_EXTS
    configuredExtSet = new Set(list)
    configuredExtWildcard = configuredExtSet.has("*")
  }

  function scheduleInitialPlayerCaptions(delayMs) {
    if (initialCaptionsTimer) clearTimeout(initialCaptionsTimer)
    initialCaptionsTimer = setTimeout(() => {
      initialCaptionsTimer = null
      emitInitialPlayerCaptions()
    }, delayMs)
  }

  function scheduleCaptureSnapshots(delayMs) {
    if (!declaredGlobalRoots.length) return
    if (snapshotTimer) clearTimeout(snapshotTimer)
    snapshotTimer = setTimeout(() => {
      snapshotTimer = null
      emitCaptureSnapshots()
    }, delayMs)
  }

  window.addEventListener("message", (ev) => {
    if (ev.source !== window || ev.data?.channel !== RULES_CHANNEL) return
    if (Array.isArray(ev.data.rules)) activeSiteRules = ev.data.rules
    if (Array.isArray(ev.data.captureRules)) activeCaptureRules = ev.data.captureRules
    if (ev.data.mediaPanel && typeof ev.data.mediaPanel === "object") {
      mediaPanelConfig = ev.data.mediaPanel
      rebuildExtConfig()
    }
    rebuildCompiledRules()
    lastSnapshotSig = ""
    scheduleInitialPlayerCaptions(100)
  })

  function notify(url, kind, preview, isDrmHint, extra = {}) {
    const sizeBytes = typeof extra.sizeBytes === "number" ? extra.sizeBytes : null
    const isLive = !!extra.isLive
    const drm = !!isDrmHint
    if (!preview) {
      const key = canonicalMediaKey(url)
      const prev = notifiedMedia.get(key)
      if (
        prev &&
        prev.kind === kind &&
        prev.isLive === isLive &&
        prev.drm === drm &&
        (sizeBytes == null || (prev.sizeBytes != null && sizeBytes <= prev.sizeBytes))
      ) {
        return
      }
      notifiedMedia.set(key, { kind, sizeBytes: sizeBytes ?? prev?.sizeBytes ?? null, isLive, drm })
      if (notifiedMedia.size > MAX_NOTIFIED_MEDIA) notifiedMedia.delete(notifiedMedia.keys().next().value)
    }
    try {
      window.postMessage(
        {
          channel: SNIFF_CHANNEL,
          url,
          kind,
          contentType: extra.contentType || "",
          sizeBytes,
          label: extra.label || null,
          isDrmHint: drm,
          isLive,
          preview: preview ? String(preview).slice(0, 2048) : null,
        },
        "*",
      )
    } catch {}
  }

  function parseTotalSize(contentRange, contentLength) {
    if (contentRange) {
      const m = String(contentRange).match(/\/\s*(\d+)\s*$/)
      if (m) {
        const total = Number(m[1])
        if (Number.isFinite(total) && total >= 0) return total
      }
    }
    if (contentLength && /^\d+$/.test(String(contentLength).trim())) {
      const len = Number(String(contentLength).trim())
      if (Number.isFinite(len) && len >= 0) return len
    }
    return null
  }

  function extractUrlExt(url) {
    const clean = String(url || "")
      .split("?")[0]
      .split("#")[0]
    const last = clean.split(/[\\/]/).pop() || ""
    const dot = last.lastIndexOf(".")
    return dot > 0 && dot < last.length - 1 ? last.slice(dot + 1).toLowerCase() : ""
  }

  function isConfiguredExt(ext) {
    if (!ext) return false
    return configuredExtWildcard || configuredExtSet.has(ext)
  }

  function matchesAnyActiveRuleUrl(url) {
    if (!compiledRuleMatchers.length) return false
    let lower = null
    for (let i = 0; i < compiledRuleMatchers.length; i++) {
      const m = compiledRuleMatchers[i]
      if (m.re) {
        if (m.re.test(url)) return true
      } else {
        if (lower === null) lower = String(url || "").toLowerCase()
        if (lower.includes(m.substr)) return true
      }
    }
    return false
  }

  function isExplicitMediaText(url, ctLower) {
    if (EXPLICIT_MEDIA_EXT_RE.test(url)) return true
    return (
      ctLower.includes("mpegurl") ||
      ctLower.includes("dash+xml") ||
      ctLower.includes("text/vtt") ||
      ctLower.includes("ttml+xml") ||
      ctLower.includes("subrip") ||
      ctLower.includes("text/srt")
    )
  }

  function shouldInspectRuleText(url, ctLower, sizeBytes) {
    if (!compiledRuleMatchers.length && !hasUnscopedRule) return false
    if (sizeBytes != null && sizeBytes > MAX_RULE_CONTENT_LENGTH) return false
    if (ctLower && !RULE_INSPECT_CT_RE.test(ctLower)) return false
    return hasUnscopedRule || matchesAnyActiveRuleUrl(url)
  }

  function looksPlaintextMediaCandidate(url, ctBase, sizeBytes) {
    if (ctBase !== "text/plain") return false
    if (sizeBytes != null && sizeBytes > MAX_PLAINTEXT_CONTENT_LENGTH) return false
    return !PLAINTEXT_SKIP_URL_RE.test(url)
  }

  function hasMediaOrSubtitleMagic(head) {
    if (!head) return false
    if (head.startsWith("#EXTM3U") || head.startsWith("[Script Info]")) return true
    if (head.includes("<MPD") || head.includes("<mpd")) return true
    if (/^WEBVTT(?:\s|$)/i.test(head)) return true
    if (/^<\?xml[^>]*>[\s\S]{0,200}<tt\b|^<tt\b/i.test(head)) return true
    return /^\d+\r?\n\d{2}:\d{2}:\d{2},\d{3}\s*-->/m.test(head)
  }

  function looksBinaryMedia(url, ctBase) {
    if (ctBase.startsWith("video/") || ctBase.startsWith("audio/") || ctBase === "application/ogg") return true
    if (NON_MEDIA_CT_RE.test(ctBase)) return false
    if (BINARY_MEDIA_URL_RE.test(url)) return true
    const ext = extractUrlExt(url)
    return !!(ext && ext !== "m3u8" && ext !== "mpd" && isConfiguredExt(ext))
  }

  function detectLiveFromHead(kind, head) {
    if (!head) return false
    if (kind === "hls") {
      if (!head.startsWith("#EXTM3U")) return false
      if (/#EXT-X-STREAM-INF\b/i.test(head)) return false
      if (/#EXT-X-ENDLIST\b/i.test(head)) return false
      if (/#EXT-X-PLAYLIST-TYPE\s*:\s*VOD\b/i.test(head)) return false
      return (
        /#EXT-X-PLAYLIST-TYPE\s*:\s*EVENT\b/i.test(head) ||
        /#EXTINF\s*:/i.test(head) ||
        /#EXT-X-TARGETDURATION\s*:/i.test(head) ||
        /#EXT-X-MEDIA-SEQUENCE\s*:/i.test(head)
      )
    }
    if (kind === "dash") {
      return /<MPD\b[^>]*\btype\s*=\s*["']dynamic["']/i.test(head)
    }
    return false
  }

  async function readStreamTextBounded(body, maxBytes) {
    if (!body?.getReader) return ""
    const reader = body.getReader()
    const decoder = new TextDecoder()
    let total = 0
    let text = ""
    try {
      while (total < maxBytes) {
        const { done, value } = await reader.read()
        if (done) break
        if (!value || !value.byteLength) continue
        const remain = maxBytes - total
        const slice = value.byteLength > remain ? value.subarray(0, remain) : value
        text += decoder.decode(slice, { stream: true })
        total += slice.byteLength
        if (total >= maxBytes) break
      }
      text += decoder.decode()
    } catch {
      // ignore stream abort/cancel errors
    } finally {
      reader.cancel().catch(() => {})
    }
    return text
  }

  async function sniffPlaintextMediaStream(body, url, ct, sizeBytes) {
    if (!body?.getReader) return
    const reader = body.getReader()
    const decoder = new TextDecoder()
    let total = 0
    let text = ""
    let matchedMagic = false
    let limit = PLAINTEXT_SNIFF_BYTES
    try {
      while (total < limit) {
        const { done, value } = await reader.read()
        if (done) break
        if (!value || !value.byteLength) continue
        const remain = limit - total
        const slice = value.byteLength > remain ? value.subarray(0, remain) : value
        text += decoder.decode(slice, { stream: true })
        total += slice.byteLength
        if (!matchedMagic) {
          const head = text.trimStart()
          if (head.length >= 16 || total >= PLAINTEXT_SNIFF_BYTES) {
            if (!hasMediaOrSubtitleMagic(head)) return
            matchedMagic = true
            limit = head.startsWith("#EXTM3U") || head.includes("<MPD") ? MAX_MANIFEST_TEXT_BYTES : 32 * 1024
          }
        }
      }
      text += decoder.decode()
      if (matchedMagic || hasMediaOrSubtitleMagic(text.trimStart())) {
        classifyAndEmit(url, ct, text, sizeBytes, false)
      }
    } catch {
      // ignore stream abort/cancel errors
    } finally {
      reader.cancel().catch(() => {})
    }
  }

  function classifyAndEmit(url, contentType, text, sizeBytes, allowRuleInspect = true) {
    const ct = (contentType || "").split(";")[0].trim().toLowerCase()
    const head = (text || "").trimStart()
    if (
      ct.includes("ttml+xml") ||
      /\.(ass|ssa|ttml|dfxp)(\?|#|$)/i.test(url) ||
      head.startsWith("[Script Info]") ||
      /^<\?xml[^>]*>[\s\S]{0,200}<tt\b|^<tt\b/i.test(head)
    ) {
      try {
        window.postMessage(
          { channel: "__ADM_SUBTITLE_SNIFF__", url, contentType: ct, preview: head.slice(0, 1024) },
          "*",
        )
      } catch {}
      return
    }
    const drmHint =
      /METHOD\s*=\s*SAMPLE-AES/i.test(head) ||
      /<ContentProtection\b/i.test(head) ||
      /edef8ba9-79d6-4ace-a3c8-27dcd51d21ed/i.test(head) ||
      /9a04f079-9840-4286-ab92-e65be0885f95/i.test(head) ||
      /94ce86fb-07ff-4f43-adb8-93d2fa968ca2/i.test(head) ||
      /com\.apple\.streamingkeydelivery/i.test(head)

    if (ct.includes("mpegurl") || /\.m3u8(\?|#|$)/i.test(url) || head.startsWith("#EXTM3U")) {
      notify(url, "hls", head, drmHint, {
        contentType: ct,
        sizeBytes,
        isLive: detectLiveFromHead("hls", head),
      })
      return
    }
    if (ct.includes("dash+xml") || /\.mpd(\?|#|$)/i.test(url) || head.includes("<MPD")) {
      notify(url, "dash", head, drmHint, {
        contentType: ct,
        sizeBytes,
        isLive: detectLiveFromHead("dash", head),
      })
      return
    }
    if (ct === "text/vtt" || /\.vtt(\?|#|$)/i.test(url) || /^WEBVTT(?:\s|$)/i.test(head)) {
      notify(url, "vtt", head, false, { contentType: ct || "text/vtt", sizeBytes })
      return
    }
    if (
      ct === "application/x-subrip" ||
      ct === "text/srt" ||
      /\.srt(\?|#|$)/i.test(url) ||
      /^\d+\r?\n\d{2}:\d{2}:\d{2},\d{3}\s*-->/m.test(head)
    ) {
      notify(url, "srt", head, false, { contentType: ct || "application/x-subrip", sizeBytes })
      return
    }

    if (allowRuleInspect && text && (hasUnscopedRule || matchesAnyActiveRuleUrl(url))) {
      try {
        window.postMessage(
          {
            channel: "__ADM_RULE_INSPECT__",
            url,
            text: String(text).slice(0, MAX_RULE_TEXT_BYTES),
          },
          "*",
        )
      } catch {}
    }
  }

  // 1. Hook window.fetch with bounded stream reading (never tee unbounded JSON/SSE/media streams)
  const origFetch = window.fetch
  if (typeof origFetch === "function") {
    window.fetch = function (input) {
      const reqUrl = typeof input === "string" ? input : input?.url || ""
      const promise = origFetch.apply(this, arguments)
      return promise.then((resp) => {
        try {
          if (
            resp &&
            (resp.status === 200 || resp.status === 206) &&
            resp.type !== "opaque" &&
            resp.body &&
            typeof resp.clone === "function"
          ) {
            const finalUrl = resp.url || reqUrl
            const ct = resp.headers?.get("content-type") || ""
            const ctLower = ct.toLowerCase()
            const ctBase = ctLower.split(";")[0].trim()
            if (STREAMING_CT_RE.test(ctBase)) return resp

            if (hasYoutubeTimedtextRule && /\/api\/timedtext/i.test(finalUrl)) {
              try {
                window.postMessage({ channel: "__ADM_TIMEDTEXT_CONTEXT__", url: finalUrl }, "*")
              } catch {}
            }

            const sizeBytes = parseTotalSize(resp.headers?.get("content-range"), resp.headers?.get("content-length"))
            if (isExplicitMediaText(finalUrl, ctLower)) {
              readStreamTextBounded(resp.clone().body, MAX_MANIFEST_TEXT_BYTES).then((txt) => {
                if (txt) classifyAndEmit(finalUrl, ct, txt, sizeBytes, true)
              })
            } else if (shouldInspectRuleText(finalUrl, ctLower, sizeBytes)) {
              readStreamTextBounded(resp.clone().body, MAX_RULE_TEXT_BYTES).then((txt) => {
                if (txt) classifyAndEmit(finalUrl, ct, txt, sizeBytes, true)
              })
            } else if (looksPlaintextMediaCandidate(finalUrl, ctBase, sizeBytes)) {
              sniffPlaintextMediaStream(resp.clone().body, finalUrl, ct, sizeBytes)
            } else if (looksBinaryMedia(finalUrl, ctBase)) {
              notify(finalUrl, extractUrlExt(finalUrl) || "", null, false, { contentType: ct, sizeBytes })
              if (window.__adm_mse_hook__?.needsChunkFingerprint?.(finalUrl)) {
                try {
                  const reader = resp.clone().body?.getReader?.()
                  if (reader) {
                    reader
                      .read()
                      .then(({ value }) => {
                        if (value) window.__adm_mse_hook__?.recordChunk(finalUrl, ct, value)
                        return reader.cancel().catch(() => {})
                      })
                      .catch(() => {})
                  }
                } catch {}
              }
            }
          }
        } catch {}
        return resp
      })
    }
  }

  // Parse from getAllResponseHeaders() so unexposed CORS headers never emit
  // Chromium's "Refused to get unsafe header" console error.
  function readXhrMediaHeaders(xhr) {
    let ct = ""
    let cr = ""
    let cl = ""
    try {
      const headers = parseRawResponseHeaders(xhr.getAllResponseHeaders())
      ct = headers["content-type"] || ""
      cr = headers["content-range"] || ""
      cl = headers["content-length"] || ""
    } catch {}
    return { ct, sizeBytes: parseTotalSize(cr, cl) }
  }

  function onXhrLoad() {
    try {
      if (this.status !== 200 && this.status !== 206) return
      const finalUrl = this.responseURL || this.__adm_url || ""
      if (!finalUrl) return
      const { ct, sizeBytes } = readXhrMediaHeaders(this)
      const ctLower = ct.toLowerCase()
      const ctBase = ctLower.split(";")[0].trim()
      if (STREAMING_CT_RE.test(ctBase)) return

      if (hasYoutubeTimedtextRule && /\/api\/timedtext/i.test(finalUrl)) {
        try {
          window.postMessage({ channel: "__ADM_TIMEDTEXT_CONTEXT__", url: finalUrl }, "*")
        } catch {}
      }

      const explicitText = isExplicitMediaText(finalUrl, ctLower)
      const ruleText = !explicitText && shouldInspectRuleText(finalUrl, ctLower, sizeBytes)
      const plainCandidate = !explicitText && !ruleText && looksPlaintextMediaCandidate(finalUrl, ctBase, sizeBytes)

      if (explicitText || ruleText || plainCandidate) {
        let txt = ""
        if (this.responseType === "" || this.responseType === "text") {
          txt = this.responseText || ""
        } else if (ruleText && this.responseType === "json" && this.response != null) {
          txt = JSON.stringify(this.response)
        }
        if (!txt) return
        if (plainCandidate && !hasMediaOrSubtitleMagic(txt.slice(0, PLAINTEXT_SNIFF_BYTES).trimStart())) return
        classifyAndEmit(finalUrl, ct, txt, sizeBytes, explicitText || ruleText)
      } else if (looksBinaryMedia(finalUrl, ctBase)) {
        notify(finalUrl, extractUrlExt(finalUrl) || "", null, false, { contentType: ct, sizeBytes })
        if (
          this.responseType === "arraybuffer" &&
          this.response instanceof ArrayBuffer &&
          window.__adm_mse_hook__?.needsChunkFingerprint?.(finalUrl)
        ) {
          window.__adm_mse_hook__?.recordChunk(finalUrl, ct, this.response)
        }
      }
    } catch {}
  }

  // 2. Hook XMLHttpRequest.prototype.open/send with one shared listener (zero per-request closures)
  const origOpen = XMLHttpRequest.prototype.open
  const origSend = XMLHttpRequest.prototype.send
  XMLHttpRequest.prototype.open = function (method, url) {
    this.__adm_url = typeof url === "string" ? url : String(url || "")
    return origOpen.apply(this, arguments)
  }
  XMLHttpRequest.prototype.send = function () {
    if (!this.__adm_bound) {
      this.__adm_bound = true
      this.addEventListener("load", onXhrLoad)
    }
    return origSend.apply(this, arguments)
  }

  // 3. Emit structured player DASH tracks (Bilibili __playinfo__, YouTube streamingData)
  //    and YouTube caption metadata when present.
  function markStructuredEmitted(url) {
    if (emittedStructuredUrls.has(url)) return false
    emittedStructuredUrls.add(url)
    if (emittedStructuredUrls.size > MAX_STRUCTURED_URLS) {
      emittedStructuredUrls.delete(emittedStructuredUrls.values().next().value)
    }
    return true
  }

  function detectSupportedVideoPage(href) {
    let u
    try {
      u = new URL(href)
    } catch {
      return null
    }
    const host = (u.hostname || "").toLowerCase()
    const path = u.pathname || "/"
    if (host === "youtu.be" && path.replace(/^\/+|\/+$/g, "").length >= 6) {
      const vid = path.replace(/^\/+|\/+$/g, "").split("/")[0]
      return { url: `https://www.youtube.com/watch?v=${vid}`, label: "YouTube" }
    }
    if (host === "youtube.com" || host.endsWith(".youtube.com")) {
      const vid =
        u.searchParams.get("v") ||
        path.match(/\/(?:shorts|live|embed)\/([A-Za-z0-9_-]{11})(?:[/?#]|$)/)?.[1] ||
        window.ytInitialPlayerResponse?.videoDetails?.videoId ||
        ""
      if (vid) return { url: `https://www.youtube.com/watch?v=${vid}`, label: "YouTube" }
    }
    if (host === "tiktok.com" || host.endsWith(".tiktok.com")) {
      if (/\/@[^/]+\/video\/\d+/.test(path) || /^\/t\/[A-Za-z0-9]+/.test(path)) {
        return { url: `${u.origin}${path}`, label: "TikTok" }
      }
    }
    if (host === "douyin.com" || host.endsWith(".douyin.com") || host === "iesdouyin.com" || host.endsWith(".iesdouyin.com")) {
      const modalId = u.searchParams.get("modal_id")
      if (modalId && /^\d+$/.test(modalId)) {
        return { url: `https://www.douyin.com/video/${modalId}`, label: "Douyin" }
      }
      if (/\/(?:video|note)\/\d+/.test(path)) {
        return { url: `${u.origin}${path}`, label: "Douyin" }
      }
    }
    if (host === "bilibili.com" || host.endsWith(".bilibili.com")) {
      if (/\/video\/(?:BV[0-9A-Za-z]+|av\d+)/i.test(path) || /\/bangumi\/play\/(?:ep|ss)\d+/i.test(path)) {
        return { url: `${u.origin}${path}${u.search}`, label: "Bilibili" }
      }
    }
    if (host === "b23.tv" && path.length > 1) {
      return { url: `${u.origin}${path}`, label: "Bilibili" }
    }
    if (host === "x.com" || host.endsWith(".x.com") || host === "twitter.com" || host.endsWith(".twitter.com")) {
      if (/\/[^/]+\/status\/\d+/.test(path) || /^\/i\/(?:status\/\d+|broadcasts\/[^/]+)/.test(path)) {
        return { url: `${u.origin}${path}`, label: "X" }
      }
    }
    if (host === "instagram.com" || host.endsWith(".instagram.com")) {
      if (/\/(?:reel|reels|p|tv|stories)\/[^/]+/.test(path)) return { url: `${u.origin}${path}`, label: "Instagram" }
    }
    if (host === "fb.watch" && path.length > 1) {
      return { url: `${u.origin}${path}`, label: "Facebook" }
    }
    if (host === "facebook.com" || host.endsWith(".facebook.com")) {
      const hasV = Boolean(u.searchParams.get("v"))
      if (
        (path.startsWith("/watch") && (hasV || path.length > 7)) ||
        /^\/reel\/[^/]+/.test(path) ||
        /\/videos\/\d+/.test(path) ||
        /^\/share\/[vr]\/[^/]+/.test(path) ||
        (path === "/video.php" && hasV)
      ) {
        return { url: `${u.origin}${path}${u.search}`, label: "Facebook" }
      }
    }
    if (host === "reddit.com" || host.endsWith(".reddit.com")) {
      if (/\/r\/[^/]+\/comments\/[^/]+/.test(path)) return { url: `${u.origin}${path}`, label: "Reddit" }
    }
    if (host === "vimeo.com" || host.endsWith(".vimeo.com")) {
      if (/^\/\d+(?:\/|$)/.test(path)) return { url: `${u.origin}${path}`, label: "Vimeo" }
    }
    if (host === "twitch.tv" || host.endsWith(".twitch.tv")) {
      if (/^\/videos\/\d+/.test(path) || host === "clips.twitch.tv" || /\/clip\/[^/]+/.test(path)) {
        return { url: `${u.origin}${path}`, label: "Twitch" }
      }
    }
    return null
  }

  function emitStructuredDashTracks() {
    let emittedDirect = 0
    try {
      const dash = window.__playinfo__?.data?.dash
      if (dash) {
        function pushBili(arr, fallbackMime) {
          for (const item of Array.isArray(arr) ? arr : []) {
            const url = item?.baseUrl || item?.base_url || item?.backupUrl?.[0]
            if (!url || !markStructuredEmitted(url)) continue
            const mime = item.mimeType || item.mime_type || fallbackMime
            const ct = item.codecs ? `${mime}; codecs="${item.codecs}"` : mime
            const lbl = item.height ? `${item.height}p` : null
            notify(url, mime.startsWith("audio/") ? "m4a" : "mp4", null, false, {
              contentType: ct,
              label: lbl,
            })
            emittedDirect++
          }
        }
        pushBili(dash.video, "video/mp4")
        pushBili(dash.audio, "audio/mp4")
      }
    } catch {}
    try {
      const resp = window.ytInitialPlayerResponse
      const formats = resp?.streamingData?.adaptiveFormats
      for (const f of Array.isArray(formats) ? formats : []) {
        const url = f?.url
        if (!url || !markStructuredEmitted(url)) continue
        const ct = f.mimeType || ""
        const sizeBytes = f.contentLength && /^\d+$/.test(String(f.contentLength)) ? Number(f.contentLength) : null
        notify(url, ct.includes("webm") ? "webm" : ct.startsWith("audio/") ? "m4a" : "mp4", null, false, {
          contentType: ct,
          sizeBytes,
          label: f.qualityLabel || null,
        })
        emittedDirect++
      }
    } catch {}
    try {
      if (emittedDirect === 0) {
        const page = detectSupportedVideoPage(location.href || "")
        if (page && markStructuredEmitted(`ytdlp:${page.url}`)) {
          const isLive = Boolean(
            window.ytInitialPlayerResponse?.videoDetails?.isLiveContent &&
              window.ytInitialPlayerResponse?.videoDetails?.isLive,
          )
          notify(page.url, "ytdlp", null, isLive, {
            contentType: "application/x-adm-ytdlp",
            label: page.label,
          })
        }
      }
    } catch {}
  }

  function projectRecord(state, path, spec) {
    function read(obj, dotted, key) {
      for (const part of dotted.split(".")) {
        const prop = part === "$key" ? key : part
        if (!prop || !obj || !Object.hasOwn(obj, prop)) return undefined
        obj = obj[prop]
      }
      return obj
    }
    const id = path.match(new RegExp(spec.key, "i"))?.[1] || read(state, spec.fallback_key)
    const item = spec.records.map((p) => read(state, p, id)).find(Boolean)
    const identity = item && read(item, spec.identity)
    if (!item || (id && identity && id !== identity)) return undefined
    const output = {}
    for (const [name, paths] of Object.entries(spec.fields)) {
      const val = paths.map((p) => p === "$key" ? id : read(item, p)).find(Boolean)
      if (typeof val === "string" || typeof val === "number") output[name] = val
    }
    return output
  }

  function safeReadGlobalRoot(rootName) {
    try {
      let val = Object.prototype.hasOwnProperty.call(window, rootName) ? window[rootName] : undefined
      for (const rule of activeCaptureRules) {
        const projections = (rule.browser_actions || []).filter((a) => a.projection?.root === rootName)
        if (!projections.length) continue
        const action = projections.find((a) => new RegExp(a.path, "i").test(location.pathname))
        return action ? projectRecord(val, location.pathname, action.projection) : undefined
      }
      if (val === undefined) {
        const el = document.getElementById(rootName)
        if (el && typeof el.textContent === "string" && el.textContent.trim()) {
          val = el.textContent
        }
      }
      if (val == null || typeof val === "function") return undefined
      if (typeof val === "string") return val.slice(0, 300_000)
      if (typeof val === "number" || typeof val === "boolean") return val
      if (typeof val === "object" && !(val instanceof Node)) {
        const serialized = JSON.stringify(val)
        if (serialized && serialized.length <= 300_000) return JSON.parse(serialized)
      }
    } catch {}
    return undefined
  }

  function emitCaptureSnapshots() {
    if (!declaredGlobalRoots.length) return
    const globals = {}
    let sig = `${location.href}|`
    let count = 0
    for (const name of declaredGlobalRoots) {
      const snap = safeReadGlobalRoot(name)
      if (snap !== undefined) {
        globals[name] = snap
        sig += `${name}:${typeof snap === "string" ? `${snap.length}:${snap.slice(0, 64)}` : JSON.stringify(snap).length};`
        count++
      }
    }
    if (count > 0 && sig !== lastSnapshotSig) {
      lastSnapshotSig = sig
      try {
        window.postMessage({ channel: SNAPSHOT_CHANNEL, url: location.href, globals }, "*")
      } catch {}
    }
  }

  function emitInitialPlayerCaptions() {
    emitStructuredDashTracks()
    emitCaptureSnapshots()
    try {
      if (!hasYoutubeTimedtextRule) return
      const resp = window.ytInitialPlayerResponse
      if (resp?.captions?.playerCaptionsTracklistRenderer) {
        window.postMessage(
          {
            channel: "__ADM_SUBTITLE_PLAYER_DATA__",
            url: location.href,
            protocol: "youtube_timedtext",
            data: { captions: resp.captions },
          },
          "*",
        )
      }
    } catch {}
  }

  scheduleInitialPlayerCaptions(600)
  window.addEventListener("yt-navigate-finish", () => scheduleInitialPlayerCaptions(300))
  window.addEventListener("popstate", () => scheduleCaptureSnapshots(200))
  window.addEventListener("hashchange", () => scheduleCaptureSnapshots(200))
})()
