// Pure-JS media sniffing filter, size threshold evaluator, live stream hint detector,
// and download payload builder shared across background, content scripts, popup, and Node tests.
;(function (root) {
  const DEFAULT_MEDIA_PANEL_EXTENSIONS = ["mp4", "mkv", "webm", "flv", "ts", "mp3", "aac", "m4a", "flac", "srt", "vtt"]

  const MANIFEST_KINDS = new Set(["hls", "dash"])
  const SUBTITLE_KINDS = new Set(["srt", "vtt"])
  const AUDIO_KINDS = new Set(["mp3", "aac", "m4a", "flac", "ogg", "oga", "opus", "wav"])

  const MIME_TO_KIND = {
    "application/vnd.apple.mpegurl": "hls",
    "application/x-mpegurl": "hls",
    "audio/mpegurl": "hls",
    "audio/x-mpegurl": "hls",
    "application/dash+xml": "dash",
    "video/mp4": "mp4",
    "video/x-m4v": "mp4",
    "video/x-matroska": "mkv",
    "video/webm": "webm",
    "video/x-flv": "flv",
    "video/mp2t": "ts",
    "video/quicktime": "mov",
    "video/x-msvideo": "avi",
    "video/avi": "avi",
    "video/ogg": "ogg",
    "video/3gpp": "3gp",
    "audio/mpeg": "mp3",
    "audio/mp3": "mp3",
    "audio/aac": "aac",
    "audio/x-aac": "aac",
    "audio/aacp": "aac",
    "audio/mp4": "m4a",
    "audio/x-m4a": "m4a",
    "audio/flac": "flac",
    "audio/x-flac": "flac",
    "audio/ogg": "ogg",
    "application/ogg": "ogg",
    "audio/opus": "opus",
    "audio/wav": "wav",
    "audio/x-wav": "wav",
    "audio/wave": "wav",
    "audio/webm": "webm",
    "text/vtt": "vtt",
    "application/x-subrip": "srt",
    "text/srt": "srt",
  }

  const EXT_TO_KIND = {
    m3u8: "hls",
    mpd: "dash",
    mp4: "mp4",
    m4v: "mp4",
    m4s: "mp4",
    mkv: "mkv",
    webm: "webm",
    weba: "webm",
    flv: "flv",
    ts: "ts",
    m2ts: "ts",
    mov: "mov",
    avi: "avi",
    "3gp": "3gp",
    mp3: "mp3",
    aac: "aac",
    m4a: "m4a",
    flac: "flac",
    ogg: "ogg",
    oga: "ogg",
    opus: "opus",
    wav: "wav",
    srt: "srt",
    vtt: "vtt",
  }

  const NON_MEDIA_MIME_PREFIXES = [
    "text/html",
    "application/xhtml",
    "text/css",
    "application/javascript",
    "text/javascript",
    "application/x-javascript",
    "image/",
    "font/",
  ]

  function getRulesApi() {
    if (root.AdmRules) return root.AdmRules
    if (typeof require === "function") {
      try {
        return require("./rules_engine.js")
      } catch {}
    }
    return null
  }

  function normalizeMediaPanelSettings(raw) {
    if (!raw || typeof raw !== "object") {
      return {
        custom_extensions: [...DEFAULT_MEDIA_PANEL_EXTENSIONS],
        min_size_kb: 512,
        excluded_domains: [],
        capture_audio_players: true,
        show_selection_bubble: true,
      }
    }
    const exts = Array.isArray(raw.custom_extensions)
      ? raw.custom_extensions
          .map((e) => {
            const s = String(e || "")
              .trim()
              .toLowerCase()
            return s === "*" ? "*" : s.replace(/^\.+/, "")
          })
          .filter(Boolean)
      : [...DEFAULT_MEDIA_PANEL_EXTENSIONS]
    const parsedMin = Number(raw.min_size_kb)
    const minSizeKb = Number.isFinite(parsedMin) && parsedMin >= 0 ? parsedMin : 512
    const excluded = Array.isArray(raw.excluded_domains)
      ? raw.excluded_domains.map((d) => String(d || "").trim()).filter(Boolean)
      : []
    return {
      custom_extensions: exts,
      min_size_kb: minSizeKb,
      excluded_domains: excluded,
      capture_audio_players: raw.capture_audio_players !== false,
      show_selection_bubble: raw.show_selection_bubble !== false,
    }
  }

  function isManifestKind(kind) {
    return MANIFEST_KINDS.has(String(kind || "").toLowerCase())
  }

  function isPageMediaKind(kind) {
    return String(kind || "").toLowerCase() === "ytdlp"
  }

  function isSubtitleKind(kind) {
    return SUBTITLE_KINDS.has(String(kind || "").toLowerCase())
  }

  function isSubtitleMediaEntry(entry) {
    if (!entry) return false
    if (entry.isSubtitle === true) return true
    if (isSubtitleKind(entry.mediaKind)) return true
    const mime = String(entry.mime || "")
      .split(";")[0]
      .trim()
      .toLowerCase()
    if (mime === "text/vtt" || mime === "application/x-subrip" || mime === "text/srt") return true
    const ext = extractUrlExtension(entry.mediaUrl || "")
    return ext === "vtt" || ext === "srt"
  }

  function buildSubtitleTrackFromEntry(entry) {
    const url = String(entry?.mediaUrl || entry?.url || "").trim()
    const ext = extractUrlExtension(url)
    const kind = String(entry?.mediaKind || "").toLowerCase()
    const formatHint = isSubtitleKind(kind) ? kind : isSubtitleKind(ext) ? ext : "vtt"
    const rawLabel = String(entry?.label || entry?.enrichedTitle || entry?.pageTitle || "").trim()
    return {
      id: `media_entry_${formatHint}_${url.slice(-24)}`,
      url,
      language: "und",
      label: rawLabel || `Subtitle (${formatHint.toUpperCase()})`,
      source_kind: "generic",
      format_hint: formatHint,
      is_default: false,
      is_translatable: false,
      base_track_id: null,
      target_language: null,
      protocol: "generic",
      headers: entry?.headers && typeof entry.headers === "object" ? { ...entry.headers } : {},
    }
  }

  function isAudioKind(kind, contentType) {
    const k = String(kind || "").toLowerCase()
    if (AUDIO_KINDS.has(k)) return true
    return String(contentType || "")
      .toLowerCase()
      .startsWith("audio/")
  }

  function extractUrlExtension(urlStr) {
    const clean = String(urlStr || "")
      .split("?")[0]
      .split("#")[0]
    const last = clean.split(/[\\/]/).pop() || ""
    const dot = last.lastIndexOf(".")
    if (dot <= 0 || dot === last.length - 1) return ""
    return last.slice(dot + 1).toLowerCase()
  }

  function parseContentLengthFromHeaders(headers) {
    if (!headers) return null
    let contentRange = null
    let contentLength = null

    if (typeof headers.get === "function") {
      contentRange = headers.get("content-range")
      contentLength = headers.get("content-length")
    } else if (Array.isArray(headers)) {
      for (const h of headers) {
        const name = String(h?.name || "").toLowerCase()
        if (name === "content-range") contentRange = h.value
        else if (name === "content-length") contentLength = h.value
      }
    } else if (typeof headers === "object") {
      for (const [k, v] of Object.entries(headers)) {
        const name = k.toLowerCase()
        if (name === "content-range") contentRange = v
        else if (name === "content-length") contentLength = v
      }
    }

    if (contentRange != null) {
      const m = String(contentRange).match(/\/\s*(\d+)\s*$/)
      if (m) {
        const total = Number(m[1])
        if (Number.isFinite(total) && total >= 0) return total
      }
    }
    if (contentLength != null) {
      const trimmed = String(contentLength).trim()
      if (/^\d+$/.test(trimmed)) {
        const len = Number(trimmed)
        if (Number.isFinite(len) && len >= 0) return len
      }
    }
    return null
  }

  function detectLiveHint(kind, textHead) {
    const k = String(kind || "").toLowerCase()
    const head = String(textHead || "").trimStart()
    if (!head) return false
    if (k === "hls") {
      if (!head.startsWith("#EXTM3U")) return false
      if (/#EXT-X-STREAM-INF\b/i.test(head)) return false
      if (/#EXT-X-ENDLIST\b/i.test(head)) return false
      if (/#EXT-X-PLAYLIST-TYPE\s*:\s*VOD\b/i.test(head)) return false
      if (/#EXT-X-PLAYLIST-TYPE\s*:\s*EVENT\b/i.test(head)) return true
      return (
        /#EXTINF\s*:/i.test(head) || /#EXT-X-TARGETDURATION\s*:/i.test(head) || /#EXT-X-MEDIA-SEQUENCE\s*:/i.test(head)
      )
    }
    if (k === "dash") {
      return /<MPD\b[^>]*\btype\s*=\s*["']dynamic["']/i.test(head)
    }
    return false
  }

  function isExplicitNonMediaMime(ct) {
    if (!ct) return false
    return NON_MEDIA_MIME_PREFIXES.some((p) => ct.startsWith(p))
  }

  function detectSubtitleMagic(head) {
    if (!head) return null
    if (/^WEBVTT(?:\s|$)/i.test(head)) return "vtt"
    if (/^\d+\r?\n\d{2}:\d{2}:\d{2},\d{3}\s*-->/m.test(head)) return "srt"
    return null
  }

  const DEFAULT_EXT_SET = new Set(DEFAULT_MEDIA_PANEL_EXTENSIONS)
  const DEFAULT_COMPILED_SETTINGS = {
    extSet: DEFAULT_EXT_SET,
    hasWildcard: false,
    minBytes: 512 * 1024,
  }
  const compiledSettingsCache = new WeakMap()

  function resolveCompiledSettings(raw) {
    if (!raw || typeof raw !== "object") return DEFAULT_COMPILED_SETTINGS
    const srcExts = Array.isArray(raw.custom_extensions) ? raw.custom_extensions : null
    const srcMin = raw.min_size_kb
    const cached = compiledSettingsCache.get(raw)
    if (
      cached &&
      cached.srcExts === srcExts &&
      cached.srcExtsLen === (srcExts ? srcExts.length : -1) &&
      cached.srcMin === srcMin
    ) {
      return cached
    }
    const cfg = normalizeMediaPanelSettings(raw)
    const extSet = new Set(cfg.custom_extensions)
    const entry = {
      srcExts,
      srcExtsLen: srcExts ? srcExts.length : -1,
      srcMin,
      extSet,
      hasWildcard: extSet.has("*"),
      minBytes: Math.max(0, Number(cfg.min_size_kb) || 0) * 1024,
    }
    compiledSettingsCache.set(raw, entry)
    return entry
  }

  function classifyMediaWithSettings(url, contentType, textHead, rawSettings, contentLengthBytes) {
    const rawCt = contentType ? String(contentType) : ""
    const semiIdx = rawCt.indexOf(";")
    const ct = (semiIdx >= 0 ? rawCt.slice(0, semiIdx) : rawCt).trim().toLowerCase()
    const head = textHead ? String(textHead).trimStart() : ""

    // Fast reject explicit non-media MIME types before any URL/settings work.
    if (!head && ct && isExplicitNonMediaMime(ct)) return null

    const urlExt = extractUrlExtension(url)
    const rulesApi = getRulesApi()

    if (ct === "application/x-adm-ytdlp") {
      return {
        kind: "ytdlp",
        category: "stream",
        isManifest: false,
        isSubtitle: false,
        isAudio: false,
        isDrmHint: false,
        isLive: false,
        sizeBytes: null,
      }
    }

    // 1. Streaming manifests (HLS / DASH) are always eligible and bypass min_size_kb.
    let manifestKind = null
    if (MIME_TO_KIND[ct] === "hls" || (head && head.startsWith("#EXTM3U")) || urlExt === "m3u8") {
      manifestKind = "hls"
    } else if (
      MIME_TO_KIND[ct] === "dash" ||
      (head && (head.includes("<MPD") || head.includes("<mpd"))) ||
      urlExt === "mpd"
    ) {
      manifestKind = "dash"
    }
    if (manifestKind) {
      return {
        kind: manifestKind,
        category: "stream",
        isManifest: true,
        isSubtitle: false,
        isAudio: false,
        isDrmHint: rulesApi ? rulesApi.detectDrmHint(head) : false,
        isLive: detectLiveHint(manifestKind, head),
        sizeBytes: typeof contentLengthBytes === "number" ? contentLengthBytes : null,
      }
    }

    if (isExplicitNonMediaMime(ct)) return null

    const { extSet, hasWildcard, minBytes } = resolveCompiledSettings(rawSettings)

    // 2. Identify non-manifest candidate kind via subtitle magic, MIME, URL extension, or wildcard MIME.
    let kind = (head ? detectSubtitleMagic(head) : null) || MIME_TO_KIND[ct] || EXT_TO_KIND[urlExt] || null
    if (!kind && hasWildcard && (ct.startsWith("video/") || ct.startsWith("audio/"))) {
      if (urlExt && /^[a-z0-9]{2,5}$/.test(urlExt)) {
        kind = urlExt
      } else {
        const sub = (ct.split("/")[1] || "").replace(/^x-/, "").split("+")[0]
        kind = sub || (ct.startsWith("audio/") ? "audio" : "video")
      }
    }
    if (!kind) return null

    // 3. Apply custom extension filter unless '*' wildcard is enabled.
    if (!hasWildcard) {
      const matched =
        extSet.has(kind) ||
        (urlExt && extSet.has(urlExt)) ||
        (kind === "opus" && extSet.has("ogg")) ||
        (kind === "m4a" && urlExt === "mp4" && extSet.has("mp4"))
      if (!matched) return null
    }

    // 4. Enforce minimum size threshold for video/audio files (subtitles & manifests are exempt).
    const subtitle = isSubtitleKind(kind)
    if (
      !subtitle &&
      minBytes > 0 &&
      typeof contentLengthBytes === "number" &&
      Number.isFinite(contentLengthBytes) &&
      contentLengthBytes >= 0 &&
      contentLengthBytes < minBytes
    ) {
      return null
    }

    const audio = isAudioKind(kind, ct)
    return {
      kind,
      category: subtitle ? "subtitle" : audio ? "audio" : "video",
      isManifest: false,
      isSubtitle: subtitle,
      isAudio: audio,
      isDrmHint: false,
      isLive: false,
      sizeBytes: typeof contentLengthBytes === "number" ? contentLengthBytes : null,
    }
  }

  function isPanelExcludedPage(pageUrl, rawSettings) {
    const cfg = normalizeMediaPanelSettings(rawSettings)
    if (!pageUrl || cfg.excluded_domains.length === 0) return false
    const rulesApi = getRulesApi()
    return rulesApi ? rulesApi.isExcludedUrl(pageUrl, cfg.excluded_domains) : false
  }

  function sanitizeBaseName(raw, maxLen = 160) {
    return (
      String(raw || "")
        // oxlint-disable-next-line no-control-regex
        .replace(/[<>:"/\\|?*\x00-\x1f]/g, "_")
        .replace(/\s+/g, " ")
        .trim()
        .replace(/^\.+|\.+$/g, "")
        .slice(0, maxLen)
        .trim()
        .replace(/^\.+|\.+$/g, "")
    )
  }

  function stripKnownMediaExtensions(name, extraExt = "") {
    let cur = String(name || "").trim()
    const extraSuffix = extraExt ? `.${String(extraExt).replace(/^\.+/, "").toLowerCase()}` : ""
    while (cur) {
      let next = cur
      if (KNOWN_MEDIA_EXT_RE.test(next)) {
        next = next.replace(KNOWN_MEDIA_EXT_RE, "")
      } else if (extraSuffix && next.toLowerCase().endsWith(extraSuffix) && next.length > extraSuffix.length) {
        next = next.slice(0, -extraSuffix.length)
      } else {
        break
      }
      next = next.trim().replace(/\.+$/, "")
      if (!next || next === cur) break
      cur = next
    }
    return cur
  }

  function extractUrlFilename(urlStr) {
    try {
      const u = new URL(urlStr)
      const seg = decodeURIComponent((u.pathname.split("/").pop() || "").trim())
      return sanitizeBaseName(seg)
    } catch {
      return ""
    }
  }

  const KNOWN_MEDIA_EXT_RE =
    /\.(mp4|m4v|m4s|mkv|webm|weba|flv|ts|m2ts|mov|avi|ogv|3gp|m4a|mp3|aac|ogg|oga|opus|flac|wav|m3u8|mpd|srt|vtt)$/i

  function detectNativeExtension(entry) {
    const mime = String(entry?.mime || "")
      .split(";")[0]
      .trim()
      .toLowerCase()
    const mimeKind = mime ? MIME_TO_KIND[mime] || null : null
    if (mime === "video/x-m4v") return "m4v"
    if (mime === "video/ogg") return "ogv"
    if (mimeKind && !isManifestKind(mimeKind)) return mimeKind
    const urlExt = extractUrlExtension(entry?.mediaUrl || "")
    if (urlExt === "m4s") return isAudioKind(String(entry?.mediaKind || "").toLowerCase(), mime) ? "m4a" : "mp4"
    if (urlExt && EXT_TO_KIND[urlExt] && !isManifestKind(EXT_TO_KIND[urlExt]))
      return urlExt === "weba" ? "webm" : urlExt === "m2ts" ? "ts" : urlExt
    const kind = String(entry?.mediaKind || "").toLowerCase()
    if (isPageMediaKind(kind)) return "mp4"
    return kind && !isManifestKind(kind) ? kind : ""
  }

  function buildMediaFilename(entry, preferredTitle) {
    const kind = String(entry?.mediaKind || "").toLowerCase()
    const rawPreferred = sanitizeBaseName(
      preferredTitle || entry?.enrichedTitle || entry?.enrichedFilename || entry?.filename || "",
    )
    if (isManifestKind(kind) || isPageMediaKind(kind)) {
      if (!rawPreferred) return "video.mp4"
      const manifestExtMatch = rawPreferred.match(/\.(mp4|mkv|webm|ts|mov|flv)$/i)
      const extSuffix = manifestExtMatch ? `.${manifestExtMatch[1].toLowerCase()}` : ".mp4"
      const maxStemLen = Math.max(1, 160 - extSuffix.length)
      const stripped = stripKnownMediaExtensions(rawPreferred)
      const stem = sanitizeBaseName(stripped, maxStemLen) || "video"
      return `${stem}${extSuffix}`
    }
    const targetExt = detectNativeExtension(entry) || "bin"
    const extSuffix = `.${targetExt}`
    const maxStemLen = Math.max(1, 160 - extSuffix.length)
    if (rawPreferred) {
      const stripped = stripKnownMediaExtensions(rawPreferred, targetExt)
      const stem = sanitizeBaseName(stripped, maxStemLen) || sanitizeBaseName(rawPreferred, maxStemLen) || "media"
      return `${stem}${extSuffix}`
    }
    const fromUrl = extractUrlFilename(entry?.mediaUrl || "")
    if (fromUrl) {
      const stripped = stripKnownMediaExtensions(fromUrl, targetExt)
      const stem = sanitizeBaseName(stripped, maxStemLen) || sanitizeBaseName(fromUrl, maxStemLen) || "media"
      return `${stem}${extSuffix}`
    }
    return `media${extSuffix}`
  }

  function buildDownloadActionPayload(entry, options = {}) {
    const mediaUrl = entry?.mediaUrl || ""
    const kind = String(entry?.mediaKind || "").toLowerCase()
    const urlExt = extractUrlExtension(mediaUrl)
    const manifest = isManifestKind(kind) || isPageMediaKind(kind) || (!kind && (urlExt === "m3u8" || urlExt === "mpd"))
    const headers = options.headers || {}
    const proxyOverride = options.proxyOverride || null
    const filename = buildMediaFilename(
      entry,
      options.filename ?? entry?.enrichedFilename ?? entry?.filename ?? entry?.pageTitle ?? "",
    )

    if (manifest) {
      return {
        type: "download_media",
        manifest_url: mediaUrl,
        filename: filename || null,
        headers,
        selection: options.selection || null,
        proxy_override: proxyOverride,
      }
    }

    const explicitNoAudio =
      options.selection &&
      Object.prototype.hasOwnProperty.call(options.selection, "audio_url") &&
      options.selection.audio_url === ""
    const pairedAudioUrl = explicitNoAudio
      ? null
      : options.pairedAudioUrl || options.selection?.audio_url || entry?.pairedAudioUrl || null
    if (pairedAudioUrl) {
      const sel = {
        video_id: null,
        audio_id: null,
        subtitle_id: null,
        audio_only: false,
        ...options.selection,
        audio_url: pairedAudioUrl,
        audio_headers: options.audioHeaders || options.selection?.audio_headers || {},
      }
      return {
        type: "download_media",
        manifest_url: mediaUrl,
        filename: filename || null,
        headers,
        selection: sel,
        proxy_override: proxyOverride,
      }
    }

    return {
      type: "download_file",
      url: mediaUrl,
      filename: filename || null,
      headers,
      proxy_override: proxyOverride,
    }
  }

  function buildMediaOfferPayload(entry, options = {}) {
    const payload = buildDownloadActionPayload(entry, options)
    const isMedia = payload.type === "download_media"
    const headers = payload.headers || {}
    const subAttachments = options.subtitleAttachments?.tracks?.length ? options.subtitleAttachments : null
    const mediaSelection = isMedia
      ? payload.selection || {
          video_id: null,
          audio_id: null,
          subtitle_id: null,
          audio_only: false,
          subtitle_attachments: subAttachments,
        }
      : subAttachments
        ? { video_id: null, audio_id: null, subtitle_id: null, audio_only: false, subtitle_attachments: subAttachments }
        : null
    const offer = {
      type: "offer_download",
      browser_download_id: null,
      url: isMedia ? payload.manifest_url : payload.url,
      final_url: null,
      filename: payload.filename || null,
      mime: entry?.mime || null,
      file_size: typeof entry?.sizeBytes === "number" && entry.sizeBytes > 0 ? entry.sizeBytes : null,
      referer: options.pageUrl || headers.Referer || null,
      cookies: headers.Cookie || null,
      user_agent: headers["User-Agent"] || null,
      headers: { ...headers },
      method: "GET",
      post_body_b64: null,
      proxy_override: payload.proxy_override || null,
      media_selection: mediaSelection,
      remux_backend: null,
    }
    const cat = String(options.category || entry?.enrichedCategory || "").trim()
    if (cat) offer.category = cat
    const subdir = String(options.subdirectory || entry?.enrichedSubdirectory || "").trim()
    if (subdir) offer.subdirectory = subdir
    const meta = options.pluginMetadata || options.metadata || entry?.enrichedMetadata
    if (meta && typeof meta === "object") {
      const normalized = {}
      for (const [k, v] of Object.entries(meta)) {
        if (v != null) normalized[k] = typeof v === "string" ? v : String(v)
      }
      if (Object.keys(normalized).length > 0) offer.plugin_metadata = normalized
    }
    return offer
  }

  const api = {
    DEFAULT_MEDIA_PANEL_EXTENSIONS,
    normalizeMediaPanelSettings,
    isManifestKind,
    isSubtitleKind,
    isSubtitleMediaEntry,
    buildSubtitleTrackFromEntry,
    isAudioKind,
    extractUrlExtension,
    parseContentLengthFromHeaders,
    detectLiveHint,
    classifyMediaWithSettings,
    isPanelExcludedPage,
    detectNativeExtension,
    buildMediaFilename,
    buildDownloadActionPayload,
    buildMediaOfferPayload,
  }

  root.AdmMediaFilter = api
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
