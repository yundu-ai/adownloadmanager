// Pure-JS rules engine shared across ADM extension Service Worker, Content Scripts, and Node tests.
;(function (root) {
  function resolveProbeLive(probeResult, fallbackEntry) {
    if (probeResult && typeof probeResult.is_live === "boolean") return probeResult.is_live
    return Boolean(fallbackEntry?.isLive)
  }

  const MEDIA_MIME_MAP = {
    "application/vnd.apple.mpegurl": "hls",
    "application/x-mpegurl": "hls",
    "audio/mpegurl": "hls",
    "audio/x-mpegurl": "hls",
    "application/dash+xml": "dash",
    "video/mp4": "mp4",
    "video/webm": "webm",
  }

  function detectBrowserName(userAgent, hasBrave = false) {
    const ua = String(userAgent || "")
    if (ua.includes("Firefox/")) return "firefox"
    if (ua.includes("Edg/") || ua.includes("EdgA/") || ua.includes("EdgiOS/")) return "edge"
    if (ua.includes("OPR/") || ua.includes("Opera/")) return "opera"
    if (hasBrave || ua.includes("Brave/")) return "brave"
    return "chrome"
  }

  function globToRegExp(pattern, flags = "") {
    const escaped = String(pattern || "").replace(/[.+^${}()|[\]\\]/g, "\\$&")
    return new RegExp(`^${escaped.replace(/\*/g, ".*").replace(/\?/g, ".")}$`, flags)
  }

  function matchesDomainPattern(host, pattern) {
    const h = String(host || "")
      .trim()
      .replace(/\.$/, "")
      .toLowerCase()
    const p = String(pattern || "")
      .trim()
      .replace(/\.$/, "")
      .toLowerCase()
    if (!h || !p) return false
    if (p === "*") return true
    if (p.startsWith("*.")) {
      const suffix = p.slice(2)
      if (!suffix) return false
      return h.length > suffix.length && h.endsWith(`.${suffix}`)
    }
    return h === p
  }

  function isExcludedDomain(host, excludedDomains) {
    if (!host || !excludedDomains) return false
    for (const pat of excludedDomains) {
      if (matchesDomainPattern(host, pat)) return true
    }
    return false
  }

  function matchesUrlPattern(urlStr, pattern) {
    const rawUrl = String(urlStr || "").trim()
    const p = String(pattern || "").trim()
    if (!rawUrl || !p) return false
    let parsed
    try {
      parsed = new URL(rawUrl)
    } catch {
      return false
    }
    if (p === "*") return true

    const host = parsed.hostname.toLowerCase()
    // Domain-only pattern (backwards compatible)
    if (!p.includes("/") && !p.includes("://")) {
      return matchesDomainPattern(host, p)
    }

    const originAndPath = `${parsed.protocol.toLowerCase()}//${parsed.host.toLowerCase()}${parsed.pathname}`
    const originAndPathWithSearch = `${originAndPath}${parsed.search}`

    // Full URL pattern with scheme (e.g. "https://host/path/*.bin")
    const schemeIdx = p.indexOf("://")
    if (schemeIdx > 0) {
      const afterScheme = p.slice(schemeIdx + 3)
      const pathSlash = afterScheme.indexOf("/")
      const normSchemeHost =
        pathSlash >= 0
          ? p.slice(0, schemeIdx + 3 + pathSlash).toLowerCase() + afterScheme.slice(pathSlash)
          : p.toLowerCase()
      const re = globToRegExp(normSchemeHost)
      return re.test(originAndPath) || re.test(originAndPathWithSearch)
    }

    // Path-only pattern (e.g. "/private/*")
    if (p.startsWith("/")) {
      const re = globToRegExp(p)
      return re.test(parsed.pathname) || re.test(`${parsed.pathname}${parsed.search}`)
    }

    // Any-host path pattern (e.g. "*/ads/*.mp4")
    if (p.startsWith("*/")) {
      const re = globToRegExp(p)
      return (
        re.test(originAndPath) ||
        re.test(originAndPathWithSearch) ||
        re.test(parsed.pathname) ||
        re.test(`${parsed.pathname}${parsed.search}`)
      )
    }

    // Host + path wildcard pattern without scheme (e.g. "*.example.com/private/*")
    const slashIdx = p.indexOf("/")
    const hostPat = p.slice(0, slashIdx).trim()
    const pathPat = p.slice(slashIdx)
    const hostMatched =
      hostPat.includes("*") && !hostPat.startsWith("*.") && hostPat !== "*"
        ? globToRegExp(hostPat.toLowerCase()).test(host)
        : matchesDomainPattern(host, hostPat)
    if (!hostMatched) return false
    const pathRe = globToRegExp(pathPat)
    return pathRe.test(parsed.pathname) || pathRe.test(`${parsed.pathname}${parsed.search}`)
  }

  function isExcludedUrl(urlStr, excludedPatterns) {
    if (!urlStr || !excludedPatterns) return false
    for (const pat of excludedPatterns) {
      if (matchesUrlPattern(urlStr, pat)) return true
    }
    return false
  }

  function detectDrmHint(textHead) {
    if (!textHead) return false
    const s = String(textHead)
    return (
      /METHOD\s*=\s*SAMPLE-AES/i.test(s) ||
      /com\.apple\.streamingkeydelivery/i.test(s) ||
      /edef8ba9-79d6-4ace-a3c8-27dcd51d21ed/i.test(s) ||
      /9a04f079-9840-4286-ab92-e65be0885f95/i.test(s) ||
      /94ce86fb-07ff-4f43-adb8-93d2fa968ca2/i.test(s) ||
      /<ContentProtection\b/i.test(s)
    )
  }

  function classifyMediaResponse(url, contentType, textHead) {
    const ct = String(contentType || "")
      .split(";")[0]
      .trim()
      .toLowerCase()
    const head = String(textHead || "").trimStart()
    let kind = MEDIA_MIME_MAP[ct] || null
    if (!kind && head.startsWith("#EXTM3U")) kind = "hls"
    if (!kind && (head.includes("<MPD") || head.includes("<mpd"))) kind = "dash"
    if (!kind && /\.m3u8(\?|#|$)/i.test(url || "")) kind = "hls"
    if (!kind && /\.mpd(\?|#|$)/i.test(url || "")) kind = "dash"
    if (!kind) return null
    return { kind, isDrmHint: detectDrmHint(head) }
  }

  function matchSiteRulesForHost(host, siteRules) {
    if (!Array.isArray(siteRules)) return []
    return siteRules.filter((rule) => {
      if (!rule || rule.enabled === false) return false
      const pats = rule.host_patterns || []
      return pats.some((p) => matchesDomainPattern(host, p))
    })
  }

  function resolveJsonPath(obj, segments, idx, out) {
    if (obj == null) return
    if (idx >= segments.length) {
      if (typeof obj === "string" && /^https?:\/\//i.test(obj.trim())) {
        out.push(obj.trim())
      }
      return
    }
    const seg = segments[idx]
    if (seg === "*") {
      if (Array.isArray(obj)) {
        for (const item of obj) resolveJsonPath(item, segments, idx + 1, out)
      } else if (typeof obj === "object") {
        for (const val of Object.values(obj)) resolveJsonPath(val, segments, idx + 1, out)
      }
    } else if (typeof obj === "object" && seg in obj) {
      resolveJsonPath(obj[seg], segments, idx + 1, out)
    }
  }

  function extractMediaFromSiteRule(rule, responseUrl, responseText) {
    if (!rule || rule.enabled === false || !responseText) return []
    const urlPats = rule.response_url_patterns || []
    if (urlPats.length > 0) {
      const matchedUrl = urlPats.some((p) => {
        try {
          return new RegExp(p, "i").test(responseUrl || "")
        } catch {
          return String(responseUrl || "")
            .toLowerCase()
            .includes(String(p).toLowerCase())
        }
      })
      if (!matchedUrl) return []
    }

    const foundUrls = []
    const jsonPaths = rule.media_json_paths || []
    if (jsonPaths.length > 0) {
      try {
        const parsed = JSON.parse(responseText)
        for (const path of jsonPaths) {
          const segs = String(path).split(".").filter(Boolean)
          resolveJsonPath(parsed, segs, 0, foundUrls)
        }
      } catch {}
    }

    for (const pattern of rule.media_regexes || []) {
      try {
        const re = new RegExp(pattern, "gi")
        let m
        while ((m = re.exec(responseText)) !== null) {
          const u = (m[1] || m[0] || "").trim()
          if (/^https?:\/\//i.test(u)) foundUrls.push(u)
          if (foundUrls.length >= 64) break
        }
      } catch {}
    }

    const seen = new Set()
    const results = []
    for (const u of foundUrls) {
      if (seen.has(u)) continue
      seen.add(u)
      const classified = classifyMediaResponse(u, "", "")
      results.push({
        mediaUrl: u,
        mediaKind: classified?.kind || (/\.mp4(\?|$)/i.test(u) ? "mp4" : "hls"),
        ruleId: rule.id || "",
      })
    }
    return results
  }

  function formatBytesShort(bytes) {
    if (!bytes || bytes <= 0) return ""
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
    if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`
    return `${bytes} B`
  }

  function buildVariantMenuModel(probeResult, fallbackEntry) {
    if (probeResult && probeResult.is_drm_protected) {
      return {
        drmProtected: true,
        drmMessage: probeResult.drm_message || "受 DRM 保护，无法下载 / DRM protected, cannot download",
        suggestedTitle: probeResult.suggested_title || fallbackEntry?.pageTitle || "video.mp4",
        items: [],
      }
    }

    if (!probeResult) {
      const url = fallbackEntry?.mediaUrl || ""
      const isLive = !!fallbackEntry?.isLive
      return {
        drmProtected: !!fallbackEntry?.isDrmHint,
        drmMessage: fallbackEntry?.isDrmHint ? "受 DRM 保护，无法下载 / DRM protected, cannot download" : null,
        isLive,
        suggestedTitle: fallbackEntry?.pageTitle || "video.mp4",
        items: fallbackEntry?.isDrmHint
          ? []
          : [
              {
                label: isLive
                  ? "🔴 Record Live (录制直播)"
                  : `[${String(fallbackEntry?.mediaKind || "MEDIA").toUpperCase()}] Best Quality`,
                manifestUrl: url,
                selection: null,
              },
            ],
      }
    }

    const defaultAudio = probeResult.audio_tracks?.[0] || null
    const defaultSub = probeResult.subtitle_tracks?.[0] || null
    const isLive = resolveProbeLive(probeResult, fallbackEntry)
    const items = []
    for (const v of probeResult.video_variants || []) {
      const est = formatBytesShort(v.estimated_bytes)
      const sizePart = est ? ` (~${est})` : ""
      items.push({
        label: `${v.label}${sizePart}`,
        manifestUrl: probeResult.manifest_url,
        selection: {
          video_id: v.id,
          audio_id: defaultAudio ? defaultAudio.id : null,
          subtitle_id: null,
          audio_only: false,
        },
      })
    }
    for (const a of probeResult.audio_tracks || []) {
      items.push({
        label: `Audio Only · ${a.label}`,
        manifestUrl: probeResult.manifest_url,
        selection: {
          video_id: null,
          audio_id: a.id,
          subtitle_id: null,
          audio_only: true,
        },
      })
    }

    return {
      drmProtected: false,
      drmMessage: null,
      isLive,
      suggestedTitle: probeResult.suggested_title || fallbackEntry?.pageTitle || "video.mp4",
      audioTracks: probeResult.audio_tracks || [],
      subtitleTracks: probeResult.subtitle_tracks || [],
      defaultSubtitleId: defaultSub ? defaultSub.id : null,
      items,
    }
  }

  function buildPopupMediaPickerModel(probeResult, fallbackEntry) {
    if (probeResult && probeResult.is_drm_protected) {
      return {
        hasProbe: true,
        drmProtected: true,
        isLive: resolveProbeLive(probeResult, fallbackEntry),
        drmMessage: probeResult.drm_message || "受 DRM 保护，无法下载 / DRM protected, cannot download",
        suggestedTitle: probeResult.suggested_title || fallbackEntry?.pageTitle || "video.mp4",
        manifestUrl: probeResult.manifest_url || fallbackEntry?.mediaUrl || "",
        videoVariants: [],
        audioTracks: [],
        subtitleTracks: [],
      }
    }

    if (!probeResult) {
      const isDrm = !!fallbackEntry?.isDrmHint
      return {
        hasProbe: false,
        drmProtected: isDrm,
        isLive: !!fallbackEntry?.isLive,
        drmMessage: isDrm ? "受 DRM 保护，无法下载 / DRM protected, cannot download" : null,
        suggestedTitle: fallbackEntry?.pageTitle || "video.mp4",
        manifestUrl: fallbackEntry?.mediaUrl || "",
        videoVariants: [],
        audioTracks: [],
        subtitleTracks: [],
      }
    }

    const videoVariants = (probeResult.video_variants || []).map((v) => {
      const est = formatBytesShort(v.estimated_bytes)
      return {
        id: v.id,
        label: est ? `${v.label} (~${est})` : v.label,
      }
    })
    const audioTracks = (probeResult.audio_tracks || []).map((a) => ({
      id: a.id,
      label: a.label,
    }))
    const subtitleTracks = (probeResult.subtitle_tracks || []).map((s) => ({
      id: s.id,
      label: s.label,
    }))

    return {
      hasProbe: true,
      drmProtected: false,
      isLive: resolveProbeLive(probeResult, fallbackEntry),
      drmMessage: null,
      suggestedTitle: probeResult.suggested_title || fallbackEntry?.pageTitle || "video.mp4",
      manifestUrl: probeResult.manifest_url || fallbackEntry?.mediaUrl || "",
      videoVariants,
      audioTracks,
      subtitleTracks,
    }
  }

  function buildPopupMediaSelection(model, uiState = {}) {
    if (!model || model.drmProtected || !model.hasProbe) return null
    const audioOnly = !!uiState.audioOnly
    if (audioOnly) {
      return {
        video_id: null,
        audio_id: uiState.audioId || model.audioTracks?.[0]?.id || null,
        subtitle_id: null,
        audio_only: true,
      }
    }
    return {
      video_id: uiState.videoId || model.videoVariants?.[0]?.id || null,
      audio_id: uiState.audioId || model.audioTracks?.[0]?.id || null,
      subtitle_id: uiState.subtitleId || null,
      audio_only: false,
    }
  }

  function applyConfigUpdate(state, msg) {
    if (!msg) return state
    if (Array.isArray(msg.capture_extensions)) {
      state.captureExtensions = new Set(
        msg.capture_extensions.map((e) => String(e).replace(/^\./, "").toLowerCase()).filter(Boolean),
      )
    }
    if (Array.isArray(msg.excluded_domains)) {
      state.excludedDomains = msg.excluded_domains.map((d) => String(d).trim()).filter(Boolean)
    }
    if (Array.isArray(msg.site_rules)) {
      state.siteRules = msg.site_rules
    }
    state.captureRules = Array.isArray(msg.capture_rules) ? msg.capture_rules : state.captureRules || []
    if (typeof msg.media_auto_best_quality === "boolean") {
      state.mediaAutoBestQuality = msg.media_auto_best_quality
    }
    if (typeof msg.force_capture_hotkey === "string" && msg.force_capture_hotkey.trim()) {
      state.forceCaptureHotkey = msg.force_capture_hotkey.trim()
    }
    if (typeof msg.bypass_capture_hotkey === "string" && msg.bypass_capture_hotkey.trim()) {
      state.bypassCaptureHotkey = msg.bypass_capture_hotkey.trim()
    }
    if (msg.media_panel && typeof msg.media_panel === "object") {
      state.mediaPanel = {
        custom_extensions: Array.isArray(msg.media_panel.custom_extensions)
          ? msg.media_panel.custom_extensions
              .map((e) => {
                const s = String(e || "")
                  .trim()
                  .toLowerCase()
                return s === "*" ? "*" : s.replace(/^\.+/, "")
              })
              .filter(Boolean)
          : [],
        min_size_kb: Number(msg.media_panel.min_size_kb) || 0,
        excluded_domains: Array.isArray(msg.media_panel.excluded_domains)
          ? msg.media_panel.excluded_domains.map((d) => String(d).trim()).filter(Boolean)
          : [],
        capture_audio_players: msg.media_panel.capture_audio_players !== false,
        show_selection_bubble: msg.media_panel.show_selection_bubble !== false,
      }
    }
    if (msg.subtitle_preferences && typeof msg.subtitle_preferences === "object") {
      state.subtitlePreferences = msg.subtitle_preferences
    }
    return state
  }

  const api = {
    detectBrowserName,
    matchesDomainPattern,
    isExcludedDomain,
    matchesUrlPattern,
    isExcludedUrl,
    detectDrmHint,
    classifyMediaResponse,
    matchSiteRulesForHost,
    extractMediaFromSiteRule,
    buildVariantMenuModel,
    buildPopupMediaPickerModel,
    buildPopupMediaSelection,
    applyConfigUpdate,
  }

  root.AdmRules = api
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
