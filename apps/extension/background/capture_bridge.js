// Background-side Capture Rule enrichment coordinator with graceful offline/timeout fallback.
;(function (root) {
  function getCaptureApi() {
    if (root.AdmCapture) return root.AdmCapture
    if (typeof require === "function") {
      try {
        return require("../media/capture_engine.js")
      } catch {}
    }
    return null
  }

  function getPairingApi() {
    if (root.AdmStreamPairing) return root.AdmStreamPairing
    if (typeof require === "function") {
      try {
        return require("../media/stream_pairing.js")
      } catch {}
    }
    return null
  }

  function hasEffectiveEnrichment(reply) {
    if (!reply || typeof reply !== "object") return false
    if (
      (typeof reply.filename === "string" && reply.filename.trim()) ||
      (typeof reply.title === "string" && reply.title.trim()) ||
      (typeof reply.category === "string" && reply.category.trim()) ||
      (typeof reply.subdirectory === "string" && reply.subdirectory.trim())
    ) {
      return true
    }
    if (
      (Array.isArray(reply.tags) && reply.tags.length > 0) ||
      (Array.isArray(reply.preferred_media_urls) && reply.preferred_media_urls.length > 0) ||
      (Array.isArray(reply.exclude_media_urls) && reply.exclude_media_urls.length > 0) ||
      (Array.isArray(reply.extra_media) && reply.extra_media.length > 0) ||
      (Array.isArray(reply.extra_subtitles) && reply.extra_subtitles.length > 0) ||
      (Array.isArray(reply.matched_plugin_ids) && reply.matched_plugin_ids.length > 0)
    ) {
      return true
    }
    if (reply.metadata && typeof reply.metadata === "object" && Object.keys(reply.metadata).length > 0) {
      return true
    }
    return false
  }

  function collectCurrentTabEntries(tabMediaMap, tabId, extraMsgMedia) {
    const map = tabMediaMap?.get(tabId)
    const byUrl = new Map()
    if (map) {
      for (const [k, v] of map.entries()) byUrl.set(k, v)
    }
    for (const m of Array.isArray(extraMsgMedia) ? extraMsgMedia : []) {
      const url = m?.mediaUrl || m?.url
      if (!url || byUrl.has(url)) continue
      byUrl.set(url, {
        mediaUrl: url,
        mediaKind: m.mediaKind || m.kind || "mp4",
        mime: m.mime || null,
        label: m.label || null,
        pageUrl: m.pageUrl || "",
        pageTitle: m.pageTitle || "",
        isDrmHint: Boolean(m.isDrmHint || m.drmProtected || m.drm_protected),
        isLive: Boolean(m.isLive),
        sizeBytes: typeof m.sizeBytes === "number" ? m.sizeBytes : null,
        detectedAt: m.detectedAt || Date.now(),
      })
    }
    return Array.from(byUrl.values())
  }

  async function enrichCaptureForTab(tabId, msg, bridge, options = {}) {
    const captureApi = options.captureApi || getCaptureApi()
    const pairingApi = options.pairingApi || getPairingApi()
    const timeoutMs = Number(options.timeoutMs) > 0 ? Number(options.timeoutMs) : 3500
    const currentEntries = collectCurrentTabEntries(bridge?.tabMedia, tabId, msg?.media)

    if (!captureApi || !bridge || bridge.mode === "disconnected" || typeof bridge.request !== "function") {
      return {
        ok: false,
        fallback: true,
        reason: "disconnected",
        entries: currentEntries,
        extraSubtitles: [],
      }
    }

    const activeMediaUrls = Array.isArray(msg?.activeMediaUrls)
      ? msg.activeMediaUrls.map((u) => String(u || "").trim()).filter(Boolean)
      : []
    const activeSet = new Set(activeMediaUrls)
    const orderedForPlugin =
      activeSet.size > 0
        ? [
            ...currentEntries.filter((e) => activeSet.has(e.mediaUrl)),
            ...currentEntries.filter((e) => !activeSet.has(e.mediaUrl)),
          ]
        : currentEntries

    const subState = bridge.subtitles?.getTabState?.(tabId) || { tracks: [] }
    const enrichReq = captureApi.buildEnrichRequest({
      pageUrl: msg?.pageUrl || currentEntries[0]?.pageUrl || "",
      host: msg?.host || "",
      pageTitle: msg?.pageTitle || currentEntries[0]?.pageTitle || null,
      fields: msg?.fields || {},
      rawSnapshots: msg?.rawSnapshots || {},
      media: orderedForPlugin,
      subtitles: Array.isArray(msg?.subtitles) && msg.subtitles.length > 0 ? msg.subtitles : subState.tracks,
    })

    let reply
    try {
      reply = await bridge.request({ type: "enrich_capture", ...enrichReq }, timeoutMs)
    } catch (err) {
      return {
        ok: false,
        fallback: true,
        reason: String(err || "enrich_capture failed"),
        entries: currentEntries,
        extraSubtitles: [],
      }
    }

    if (!reply || reply.type !== "capture_enriched") {
      return {
        ok: false,
        fallback: true,
        reason: reply?.message || "unexpected daemon reply",
        entries: currentEntries,
        extraSubtitles: [],
      }
    }

    if (!hasEffectiveEnrichment(reply)) {
      return {
        ok: true,
        fallback: false,
        noop: true,
        entries: currentEntries,
        extraSubtitles: [],
        enrichment: null,
      }
    }

    const applied = captureApi.applyEnrichmentToTabMedia(currentEntries, reply, activeMediaUrls)
    const nextMap = new Map()
    const MAX_TAB_ENTRIES = 80
    for (const item of applied.entries.slice(0, MAX_TAB_ENTRIES)) nextMap.set(item.mediaUrl, item)
    if (bridge.tabMedia && tabId >= 0) {
      bridge.tabMedia.set(tabId, nextMap)
      pairingApi?.pairTabMediaEntries?.(nextMap.values())
    }

    const finalEntries = Array.from(nextMap.values())
    if (applied.extraSubtitles.length > 0 && bridge.subtitles?.recordTabSubtitles && tabId >= 0) {
      bridge.subtitles.recordTabSubtitles(tabId, {
        tracks: applied.extraSubtitles,
        pageUrl: enrichReq.page_url,
        pageTitle: applied.enrichment?.title || enrichReq.page_title || "",
      })
    }

    const sendTabMsg =
      options.sendTabMessage ||
      ((id, payload) => {
        try {
          if (typeof chrome !== "undefined" && chrome.tabs?.sendMessage) {
            chrome.tabs.sendMessage(id, payload).catch(() => {})
          }
        } catch {}
      })

    if (tabId >= 0) {
      for (const item of finalEntries) {
        sendTabMsg(tabId, { kind: "tab_media_detected", entry: item })
      }
      sendTabMsg(tabId, {
        kind: "tab_media_enriched",
        entries: finalEntries,
        extraSubtitles: applied.extraSubtitles,
        enrichment: applied.enrichment,
      })
    }

    return {
      ok: true,
      fallback: false,
      entries: finalEntries,
      extraSubtitles: applied.extraSubtitles,
      enrichment: applied.enrichment,
    }
  }

  function mergeStoredEnrichment(tabMediaMap, tabId, msg) {
    if (!msg || !tabMediaMap) return msg
    const stored =
      (tabId >= 0 ? tabMediaMap.get(tabId)?.get(msg.mediaUrl) : null) ||
      Array.from(tabMediaMap.values())
        .map((m) => m?.get(msg.mediaUrl))
        .find(Boolean)
    if (!stored) return msg
    return {
      ...msg,
      enrichedFilename: msg.enrichedFilename || stored.enrichedFilename || null,
      enrichedCategory: msg.enrichedCategory || msg.category || stored.enrichedCategory || null,
      enrichedSubdirectory: msg.enrichedSubdirectory || msg.subdirectory || stored.enrichedSubdirectory || null,
      enrichedMetadata: msg.enrichedMetadata || msg.metadata || stored.enrichedMetadata || null,
    }
  }

  function handleMessage(msg, sender, sendResponse, bridge) {
    if (msg?.kind !== "enrich_capture_for_tab") return false
    bridge.replyAsync(enrichCaptureForTab(sender?.tab?.id ?? -1, msg, bridge), sendResponse)
    return true
  }

  const api = { enrichCaptureForTab, mergeStoredEnrichment, handleMessage }
  root.AdmCaptureBridge = api
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
