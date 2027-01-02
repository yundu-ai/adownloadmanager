// Background-side Subtitle Track state store, DownSub session manager, and IPC bridge.
class AdmSubtitleBridge {
  constructor(admBridge) {
    this.bridge = admBridge
    this.tabSubtitles = new Map()
    const sessionStore = typeof chrome !== "undefined" ? chrome.storage?.session || chrome.storage?.local : null
    this.downSub = typeof AdmDownSub !== "undefined" ? new AdmDownSub.DownSubSessionManager(sessionStore) : null
  }

  clearTab(tabId) {
    this.tabSubtitles.delete(tabId)
  }

  getTabState(tabId) {
    return (
      this.tabSubtitles.get(tabId) || {
        tracks: [],
        translationLanguages: [],
        pageUrl: "",
        pageTitle: "",
        timedtextContext: null,
      }
    )
  }

  async openDownSubFallback(pageUrl, pageTitle, saveDir, openTab = true) {
    if (!pageUrl || !this.downSub) return null
    const targetUrl = AdmDownSub.buildDownSubUrl(pageUrl)
    let tabId = null
    if (openTab && typeof chrome !== "undefined" && chrome.tabs?.create) {
      try {
        const created = await chrome.tabs.create({ url: targetUrl })
        tabId = created?.id ?? null
      } catch {}
    }
    await this.downSub.createSession({
      tabId,
      pageUrl,
      pageTitle: pageTitle || "",
      saveDir: saveDir || null,
    })
    return targetUrl
  }

  async matchDownSubDownload(item) {
    if (!this.downSub) return { matched: false }
    return this.downSub.matchDownload(item)
  }

  onHeadersReceived(details, preParsedCt = null) {
    if (details.tabId < 0 || (details.statusCode !== 200 && details.statusCode !== 206)) return
    if (typeof AdmSubtitles === "undefined") return
    const ctValue =
      preParsedCt !== null
        ? preParsedCt
        : details.responseHeaders?.find((h) => h.name.toLowerCase() === "content-type")?.value || ""
    const classified = AdmSubtitles.classifySubtitleResponse(details.url, ctValue, "")
    if (!classified) return
    const track = {
      id: `net_${classified.formatHint}_${details.url.slice(-24)}`,
      url: details.url,
      language: "und",
      label: `Subtitle (${classified.formatHint.toUpperCase()})`,
      source_kind: "generic",
      format_hint: classified.formatHint,
      is_default: false,
      is_translatable: false,
      base_track_id: null,
      target_language: null,
      protocol: "generic",
      headers: details.initiator ? { Referer: details.initiator } : {},
    }
    this.recordTabSubtitles(details.tabId, {
      tracks: [track],
      pageUrl: details.initiator || "",
      pageTitle: "",
    })
  }

  async recordTabSubtitles(tabId, payload) {
    if (tabId < 0 || typeof AdmSubtitles === "undefined") return
    const prev = this.getTabState(tabId)
    let pageUrl = payload.pageUrl || prev.pageUrl || ""
    let pageTitle = payload.pageTitle || prev.pageTitle || ""
    if (!pageTitle || !pageUrl) {
      try {
        const tab = await chrome.tabs.get(tabId)
        if (tab) {
          if (!pageTitle && tab.title) pageTitle = tab.title
          if (!pageUrl && tab.url) pageUrl = tab.url
        }
      } catch {}
    }

    const timedtextContext = payload.timedtextContext || prev.timedtextContext || null
    const mergedTracks = AdmSubtitles.mergeAndDeduplicateSubtitles(prev.tracks, payload.tracks || [], {
      replaceProtocol: payload.replaceProtocol || null,
      replaceCid: payload.replaceCid || null,
    }).slice(0, 100)
    const translationLanguages =
      Array.isArray(payload.translationLanguages) && payload.translationLanguages.length > 0
        ? payload.translationLanguages
        : prev.translationLanguages

    const nextSig = `${mergedTracks.map((t) => `${t.protocol}:${t.url}`).join("\n")}|${translationLanguages.length}|${timedtextContext?.pot || ""}`
    if (prev._sig === nextSig && prev.pageUrl === pageUrl && prev.pageTitle === pageTitle) {
      return
    }

    const next = {
      tracks: mergedTracks,
      translationLanguages,
      pageUrl,
      pageTitle,
      timedtextContext,
      _sig: nextSig,
    }
    this.tabSubtitles.set(tabId, next)
    while (this.tabSubtitles.size > 200) {
      this.tabSubtitles.delete(this.tabSubtitles.keys().next().value)
    }

    const publicState = {
      tracks: mergedTracks,
      translationLanguages,
      pageUrl,
      pageTitle,
      timedtextContext,
    }
    try {
      chrome.tabs.sendMessage(tabId, { kind: "tab_subtitles_detected", state: publicState }).catch(() => {})
    } catch {}

    if (mergedTracks.length > 0 && this.bridge.mode !== "disconnected") {
      this.bridge
        .request({
          type: "subtitles_detected",
          tab_id: tabId,
          page_url: pageUrl,
          page_title: pageTitle || null,
          tracks: mergedTracks,
        })
        .catch(() => {})
    }
  }

  async enrichSubtitleTracks(rawTracks, pageUrl) {
    return Promise.all(
      (Array.isArray(rawTracks) ? rawTracks : []).map(async (track) => {
        const headers = { ...track.headers }
        if (pageUrl && !headers.Referer) headers.Referer = pageUrl
        headers["User-Agent"] = navigator.userAgent
        const cookies = track?.url ? await collectBrowserCookies(track.url) : null
        if (cookies) headers.Cookie = cookies
        return { ...track, headers }
      }),
    )
  }

  async downloadSubtitles(msg) {
    const enrichedTracks = await this.enrichSubtitleTracks(msg.tracks, msg.pageUrl)
    const baseHeaders = { "User-Agent": navigator.userAgent }
    if (msg.pageUrl) baseHeaders.Referer = msg.pageUrl
    const proxyOverride = msg.pageUrl ? await AdmProxy.detectProxyOverrideForUrl(msg.pageUrl) : null
    return this.bridge.request(
      {
        type: "download_subtitles",
        tracks: enrichedTracks,
        title: msg.pageTitle || msg.title || null,
        page_url: msg.pageUrl || null,
        output_format: msg.outputFormat || null,
        bilingual_merge: !!msg.bilingualMerge,
        headers: baseHeaders,
        proxy_override: proxyOverride,
      },
      15000,
    )
  }

  async downloadDirectVideoWithSubtitles(msg) {
    const [headers, proxyOverride, enrichedTracks] = await Promise.all([
      buildMediaRequestHeaders(msg.mediaUrl, msg.pageUrl),
      AdmProxy.detectProxyOverrideForUrl(msg.mediaUrl),
      this.enrichSubtitleTracks(msg.subtitleAttachments?.tracks, msg.pageUrl),
    ])
    const titleName = sanitizeTitleFilename(msg.filename || msg.pageTitle || "")
    const res = await this.bridge.request({
      type: "download_video_with_subtitles",
      url: msg.mediaUrl,
      filename: titleName || null,
      headers,
      proxy_override: proxyOverride,
      subtitle_attachments: { ...msg.subtitleAttachments, tracks: enrichedTracks },
    })
    return { ok: true, res }
  }

  async downloadManifestWithEnrichedSubtitles(msg) {
    const [headers, proxyOverride, enrichedTracks] = await Promise.all([
      buildMediaRequestHeaders(msg.mediaUrl, msg.pageUrl),
      AdmProxy.detectProxyOverrideForUrl(msg.mediaUrl),
      this.enrichSubtitleTracks(msg.selection?.subtitle_attachments?.tracks, msg.pageUrl),
    ])
    const selection = {
      ...msg.selection,
      subtitle_attachments: { ...msg.selection.subtitle_attachments, tracks: enrichedTracks },
    }
    const payload = AdmMediaFilter.buildDownloadActionPayload(
      { mediaUrl: msg.mediaUrl, mediaKind: msg.mediaKind, pageTitle: msg.pageTitle },
      { headers, selection, proxyOverride, filename: msg.filename || msg.pageTitle || "" },
    )
    const res = await this.bridge.request(payload)
    return { ok: true, res }
  }

  isSubtitleMediaEntry(msg) {
    if (
      typeof AdmMediaFilter !== "undefined" &&
      typeof AdmMediaFilter.isSubtitleMediaEntry === "function"
    ) {
      return AdmMediaFilter.isSubtitleMediaEntry(msg)
    }
    const kind = String(msg?.mediaKind || "").toLowerCase()
    return kind === "vtt" || kind === "srt"
  }

  async downloadSubtitleEntry(msg) {
    const track =
      typeof AdmMediaFilter !== "undefined" &&
      typeof AdmMediaFilter.buildSubtitleTrackFromEntry === "function"
        ? AdmMediaFilter.buildSubtitleTrackFromEntry(msg)
        : {
            id: `media_entry_vtt_${String(msg.mediaUrl || "").slice(-24)}`,
            url: String(msg.mediaUrl || ""),
            language: "und",
            label: msg.label || "Subtitle (VTT)",
            source_kind: "generic",
            format_hint: "vtt",
            is_default: false,
            is_translatable: false,
            base_track_id: null,
            target_language: null,
            protocol: "generic",
            headers: {},
          }
    const pageTitle = msg.pageTitle || msg.title || msg.filename || "subtitle"
    const res = await this.downloadSubtitles({
      tracks: [track],
      pageUrl: msg.pageUrl || "",
      pageTitle,
    })
    const done =
      res?.type === "subtitles_download_result" &&
      Array.isArray(res.output_paths) &&
      res.output_paths.length > 0
    if (done) {
      return {
        ok: true,
        accepted: true,
        subtitle: true,
        taskId: res.task_ids?.[0] || null,
        title: pageTitle,
        fallbackUsed: res.fallback_used || null,
        result: res,
      }
    }
    const downsubRecommended =
      res?.type === "subtitles_download_result" &&
      !!res.downsub_url &&
      (!res.output_paths || res.output_paths.length === 0)
    return {
      ok: false,
      subtitle: true,
      error:
        res?.type === "error"
          ? res.message || "subtitle download failed"
          : downsubRecommended
            ? "subtitle link unavailable; try the DownSub fallback"
            : "subtitle download failed",
      downsubRecommended,
      downsubUrl: res?.downsub_url || null,
      result: res,
    }
  }

  handleMessage(msg, sender, sendResponse) {
    if (msg.kind === "subtitles_sniffed") {
      this.recordTabSubtitles(sender.tab?.id ?? -1, msg)
      return { handled: true, async: false }
    }
    if (msg.kind === "open_downsub_session") {
      ;(async () => {
        const downsubUrl = await this.openDownSubFallback(msg.pageUrl, msg.pageTitle || "", msg.saveDir || null, true)
        sendResponse({ ok: !!downsubUrl, downsubUrl })
      })()
      return { handled: true, async: true }
    }
    if (msg.kind === "download_subtitles_for_panel") {
      ;(async () => {
        try {
          const res = await this.downloadSubtitles(msg)
          const downsubRecommended =
            res.type === "subtitles_download_result" &&
            !!res.downsub_url &&
            (!res.output_paths || res.output_paths.length === 0)
          sendResponse({
            ok: res.type === "subtitles_download_result" && !downsubRecommended,
            downsubRecommended,
            downsubUrl: res.downsub_url || null,
            result: res,
            error: res.type === "error" ? res.message : null,
          })
        } catch (err) {
          sendResponse({ ok: false, error: String(err) })
        }
      })()
      return { handled: true, async: true }
    }
    if (msg.kind === "popup_download_media" && this.isSubtitleMediaEntry(msg)) {
      this.bridge.replyAsync(this.downloadSubtitleEntry(msg), sendResponse)
      return { handled: true, async: true }
    }
    if (
      msg.kind === "popup_download_media" &&
      (msg.mediaKind === "mp4" || msg.mediaKind === "webm") &&
      msg.subtitleAttachments?.tracks?.length > 0
    ) {
      this.bridge.replyAsync(this.downloadDirectVideoWithSubtitles(msg), sendResponse)
      return { handled: true, async: true }
    }
    if (msg.kind === "popup_download_media" && msg.selection?.subtitle_attachments?.tracks?.length > 0) {
      this.bridge.replyAsync(this.downloadManifestWithEnrichedSubtitles(msg), sendResponse)
      return { handled: true, async: true }
    }
    return { handled: false, async: false }
  }
}

if (typeof globalThis !== "undefined") {
  globalThis.AdmSubtitleBridge = AdmSubtitleBridge
}
if (typeof module !== "undefined" && module.exports) {
  module.exports = { AdmSubtitleBridge }
}
