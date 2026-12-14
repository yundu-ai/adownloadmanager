// ADM MV3 Background Script (shared across Chromium Service Worker & Firefox MV3 background.scripts).
if (typeof importScripts === "function") {
  importScripts(
    "/background/post_cache.js",
    "/background/offer_manager.js",
    "/background/refresh_session.js",
    "/media/rules_engine.js",
    "/media/active_binding.js",
    "/media/capture_engine.js",
    "/background/capture_bridge.js",
    "/subtitles/sniffer.js",
    "/subtitles/downsub_session.js",
    "/subtitles/bridge.js",
    "/media/stream_pairing.js",
    "/media/filter.js",
    "/content/bulk_capture.js",
    "/background/proxy_helper.js",
    "/background/ipc_transport.js",
  )
}

const DEFAULT_WS_URL = "ws://127.0.0.1:17890"
const NATIVE_HOST = "com.adm.downloader"

class AdmBridge {
  constructor() {
    this.captureExtensions = new Set([
      "zip",
      "rar",
      "7z",
      "exe",
      "msi",
      "iso",
      "mp4",
      "mkv",
      "webm",
      "mp3",
      "pdf",
      "bin",
    ])
    this.excludedDomains = []
    this.siteRules = []
    this.captureRules = []
    this.subtitlePreferences = null
    this.mediaAutoBestQuality = false
    this.forceCaptureHotkey = "Alt+Shift"
    this.bypassCaptureHotkey = "Alt"
    this.mediaPanel = AdmMediaFilter.normalizeMediaPanelSettings(null)
    this.captureEnabled = true
    this.altSuppressed = false
    this.forceCaptureHeld = false
    this.refreshStore = new AddressRefreshSessionStore()
    this.refreshStore.hydrate()
    this.pausedDownloads = new Map()
    this.bulkSessions = new Map()
    this.offerManager = new PendingOfferManager((offerId) => {
      this.request({ type: "respond_download_offer", offer_id: offerId, action: "reject" }).catch(() => {})
    })
    this.postCache = new PostRequestCache()
    this.tabMedia = new Map()
    this.subtitles = new AdmSubtitleBridge(this)
    this.tasks = new Map()

    this.storageReady = loadCaptureEnabled().then((enabled) => {
      this.captureEnabled = enabled
      updateCaptureBadge(enabled)
    })

    this.transport = new AdmIpcTransport({
      defaultWsUrl: DEFAULT_WS_URL,
      nativeHost: NATIVE_HOST,
      onEnvelope: (env) => this.onEnvelope(env),
      onConnected: () => this.onConnected(),
      onDisconnect: () => this.offerManager.releaseAllToBrowser(),
    })

    this.setupListeners()
    this.transport.connect()
  }

  get mode() {
    return this.transport.mode
  }

  request(body, timeoutMs = 5000) {
    return this.transport.request(body, timeoutMs)
  }

  setupListeners() {
    chrome.downloads.onCreated.addListener((item) => this.onDownloadCreated(item))
    if (chrome.downloads.onDeterminingFilename) {
      chrome.downloads.onDeterminingFilename.addListener((item, suggest) => this.decideDownload(item, suggest))
    }

    chrome.webRequest.onBeforeRequest.addListener(
      (details) => this.postCache.record(details),
      { urls: ["<all_urls>"] },
      ["requestBody"],
    )
    const onBeforeSendHeaders = (details) => this.postCache.attachRequestHeaders(details)
    try {
      chrome.webRequest.onBeforeSendHeaders.addListener(onBeforeSendHeaders, { urls: ["<all_urls>"] }, [
        "requestHeaders",
        "extraHeaders",
      ])
    } catch {
      chrome.webRequest.onBeforeSendHeaders.addListener(onBeforeSendHeaders, { urls: ["<all_urls>"] }, [
        "requestHeaders",
      ])
    }
    chrome.webRequest.onHeadersReceived.addListener(
      (details) => this.onHeadersReceived(details),
      { urls: ["<all_urls>"] },
      ["responseHeaders"],
    )

    chrome.runtime.onInstalled.addListener(() => registerAdmContextMenus())
    chrome.contextMenus.onClicked.addListener((info, tab) => this.onContextMenuClick(info, tab))
    chrome.tabs.onRemoved.addListener((tabId) => {
      this.tabMedia.delete(tabId)
      this.subtitles.clearTab(tabId)
    })
    chrome.runtime.onMessage.addListener((msg, sender, sendResponse) =>
      this.handleRuntimeMessage(msg, sender, sendResponse),
    )
  }

  async onContextMenuClick(info, tab) {
    if (info.menuItemId === "adm-download-link") {
      const targetUrl = info.linkUrl || info.srcUrl
      if (targetUrl) await this.sendManualOffer(targetUrl, info.pageUrl || tab?.url || null)
      return
    }
    if (
      (info.menuItemId === "adm-download-selection" || info.menuItemId === "adm-download-all-links") &&
      tab?.id != null
    ) {
      const scope = info.menuItemId === "adm-download-selection" ? "selection" : "all"
      await openBulkPickerForTab(tab, scope, info.frameId, this.bulkSessions)
      return
    }
    if (info.menuItemId === "adm-sync-grabber-cookie") {
      await this.syncGrabberCookieFromTab(tab || { url: info.pageUrl }, null, true)
    }
  }

  async sendManualOffer(targetUrl, referer) {
    const [cookies, proxyOverride] = await Promise.all([
      collectBrowserCookies(targetUrl),
      AdmProxy.detectProxyOverrideForUrl(targetUrl),
    ])
    await this.request({
      type: "offer_download",
      browser_download_id: null,
      url: targetUrl,
      referer: referer || null,
      cookies,
      user_agent: navigator.userAgent,
      proxy_override: proxyOverride,
    }).catch(() => {})
  }

  handleRuntimeMessage(msg, sender, sendResponse) {
    const subHandled = this.subtitles.handleMessage(msg, sender, sendResponse)
    if (subHandled.handled) return subHandled.async
    if (AdmCaptureBridge.handleMessage(msg, sender, sendResponse, this)) return true
    if (msg.kind === "modifier_state") {
      this.altSuppressed = !!msg.suppressed
      this.forceCaptureHeld = !!msg.forced
      return false
    }
    if (msg.kind === "force_capture_link" && msg.url) {
      this.sendManualOffer(msg.url, msg.referer || sender.tab?.url || null)
      return false
    }
    if (msg.kind === "media_sniffed") {
      this.recordMedia(sender.tab?.id ?? -1, {
        mediaUrl: msg.mediaUrl,
        mediaKind: msg.mediaKind,
        mime: msg.mime || null,
        pageUrl: msg.pageUrl,
        pageTitle: msg.pageTitle,
        label: msg.label || null,
        preview: msg.preview,
        isDrmHint: !!msg.isDrmHint,
        isLive: !!msg.isLive,
        sizeBytes: typeof msg.sizeBytes === "number" ? msg.sizeBytes : null,
      })
      return false
    }
    if (msg.kind === "exclude_media_panel_domain") {
      this.handleExcludeMediaPanelDomain(msg.domain, sendResponse)
      return true
    }
    if (msg.kind === "get_site_rules") {
      sendResponse({
        siteRules: this.siteRules,
        captureRules: this.captureRules,
        mediaAutoBestQuality: this.mediaAutoBestQuality,
        forceCaptureHotkey: this.forceCaptureHotkey,
        bypassCaptureHotkey: this.bypassCaptureHotkey,
        mediaPanel: this.mediaPanel,
        subtitlePreferences: this.subtitlePreferences,
      })
      return false
    }
    if (msg.kind === "get_bulk_session") {
      this.replyAsync(
        getBulkSessionWithQueues(msg.sessionId, this.bulkSessions, (b, t) => this.request(b, t)),
        sendResponse,
      )
      return true
    }
    if (msg.kind === "open_bulk_picker_with_links") {
      openBulkPickerWithLinks(
        {
          links: msg.links,
          pageUrl: msg.pageUrl || sender.tab?.url || "",
          pageTitle: msg.pageTitle || sender.tab?.title || "",
        },
        this.bulkSessions,
      )
      sendResponse({ ok: true })
      return false
    }
    if (msg.kind === "probe_bulk_sizes") {
      this.replyAsync(probeBulkSizesRequest(msg.urls, msg.concurrency), sendResponse)
      return true
    }
    if (msg.kind === "submit_bulk_links") {
      this.replyAsync(
        submitBulkLinksRequest(msg, (b, t) => this.request(b, t)),
        sendResponse,
      )
      return true
    }
    if (msg.kind === "probe_media_for_panel") {
      this.replyAsync(
        probeMediaRequest(msg, (b, t) => this.request(b, t)),
        sendResponse,
      )
      return true
    }
    if (msg.kind === "popup_sync_grabber_cookie") {
      this.replyAsync(
        resolveTabForCookieSync(msg).then((tab) => this.syncGrabberCookieFromTab(tab, msg.projectId || null, false)),
        sendResponse,
      )
      return true
    }
    if (msg.kind === "popup_state") {
      this.storageReady.then(() =>
        sendResponse({
          mode: this.mode,
          captureEnabled: this.captureEnabled,
          tasks: Array.from(this.tasks.values()),
          media: Array.from(this.tabMedia.get(msg.tabId)?.values() || []),
          subtitles: this.subtitles.getTabState(msg.tabId),
          subtitlePreferences: this.subtitlePreferences,
        }),
      )
      return true
    }
    if (msg.kind === "popup_set_capture_enabled") {
      saveCaptureEnabled(msg.enabled).then((enabled) => {
        this.captureEnabled = enabled
        updateCaptureBadge(enabled)
        sendResponse({ ok: true, captureEnabled: enabled })
      })
      return true
    }
    if (msg.kind === "popup_download_media") {
      this.replyAsync(
        downloadMediaRequest(
          AdmCaptureBridge.mergeStoredEnrichment(this.tabMedia, sender.tab?.id ?? msg.tabId ?? -1, msg),
          (b, t) => this.request(b, t),
        ),
        sendResponse,
      )
      return true
    }
    if (msg.kind === "popup_reconnect") {
      this.transport.connect()
      sendResponse({ ok: true })
      return false
    }
    return false
  }

  replyAsync(promise, sendResponse) {
    Promise.resolve(promise)
      .then((res) => sendResponse(res))
      .catch((err) => sendResponse({ ok: false, error: String(err) }))
  }

  async handleExcludeMediaPanelDomain(domain, sendResponse) {
    const normalized = String(domain || "")
      .trim()
      .toLowerCase()
    if (!normalized) return sendResponse({ ok: false, error: "empty domain" })
    this.mediaPanel = AdmMediaFilter.normalizeMediaPanelSettings(this.mediaPanel)
    if (!this.mediaPanel.excluded_domains.some((d) => d.toLowerCase() === normalized)) {
      this.mediaPanel.excluded_domains.push(normalized)
      this.broadcastSiteRulesToTabs()
    }
    try {
      if (this.mode !== "disconnected") {
        await this.request({ type: "exclude_media_panel_domain", domain: normalized }, 5000)
      }
      sendResponse({ ok: true, domain: normalized })
    } catch (err) {
      sendResponse({ ok: false, error: String(err) })
    }
  }

  async syncGrabberCookieFromTab(tab, projectId = null, notifyTab = false) {
    const res = await syncGrabberCookieForTab(tab, (b, t) => this.request(b, t), {
      projectId,
      mode: this.mode,
    })
    if (notifyTab) notifyTabCookieSyncToast(tab?.id, res)
    return res
  }

  async onConnected() {
    try {
      const browser = AdmRules.detectBrowserName(navigator.userAgent || "", Boolean(navigator.brave))
      const welcome = await this.request({
        type: "hello",
        client_version: chrome.runtime.getManifest().version,
        browser,
        auth_token: this.transport.authToken,
      })
      if (welcome.type === "welcome") {
        this.transport.setAuthConfig(welcome.auth_token, welcome.ws_url || DEFAULT_WS_URL)
        AdmRules.applyConfigUpdate(this, welcome)
        this.mediaPanel = AdmMediaFilter.normalizeMediaPanelSettings(this.mediaPanel)
        this.broadcastSiteRulesToTabs()
      }
      const list = await this.request({ type: "list_tasks" })
      if (list.type === "task_list") {
        for (const t of list.tasks) this.tasks.set(t.task_id, t)
      }
      if (this.transport.mode === "native" && this.transport.authToken) {
        await this.transport.upgradeToWebSocket(1500)
      }
    } catch {}
  }

  onEnvelope(env) {
    if (!env) return
    if (env.type === "task_progress") {
      this.tasks.set(env.task_id, env)
    } else if (env.type === "download_offer_resolved") {
      this.offerManager.resolve(env.offer_id, !!env.accepted)
    } else if (env.type === "config_updated") {
      AdmRules.applyConfigUpdate(this, env)
      this.mediaPanel = AdmMediaFilter.normalizeMediaPanelSettings(this.mediaPanel)
      this.broadcastSiteRulesToTabs()
    } else if (env.type === "address_refresh_started") {
      this.startRefreshSession(env)
    } else if (env.type === "address_refresh_ended") {
      this.refreshStore.clear(env.task_id || null)
    } else if (env.type === "down_sub_session_started") {
      this.subtitles.openDownSubFallback(env.page_url, env.page_title || "", env.save_dir || null, false)
    }
  }

  startRefreshSession(env) {
    const knownTaskUrl = this.tasks.get(env.task_id)?.url || null
    this.refreshStore.start(env, knownTaskUrl)
    if (env.referer && /^https?:\/\//i.test(env.referer)) {
      try {
        chrome.tabs.create({ url: env.referer })
      } catch {}
    }
  }

  broadcastSiteRulesToTabs() {
    broadcastConfigToAllTabs({
      kind: "site_rules_updated",
      siteRules: this.siteRules,
      captureRules: this.captureRules,
      mediaAutoBestQuality: this.mediaAutoBestQuality,
      forceCaptureHotkey: this.forceCaptureHotkey,
      bypassCaptureHotkey: this.bypassCaptureHotkey,
      mediaPanel: this.mediaPanel,
      subtitlePreferences: this.subtitlePreferences,
    })
  }

  onDownloadCreated(item) {
    if (this.mode === "disconnected" || !this.captureEnabled || this.altSuppressed) return
    const url = item.finalUrl || item.url
    if (!url || !/^https?:\/\//i.test(url)) return
    this.pausedDownloads.set(item.id, { item })
    chrome.downloads.pause(item.id, () => {
      void chrome.runtime.lastError
      if (!chrome.downloads.onDeterminingFilename) {
        this.decideDownload(item, () => {})
      }
    })
  }

  decideDownload(item, suggest) {
    if (!this.pausedDownloads.has(item.id)) return false
    this.pausedDownloads.delete(item.id)

    const url = item.finalUrl || item.url
    const ext = extractExtension(item.filename || url)
    const cachedRefresh = this.refreshStore.current
    const mayMatchRefresh =
      !this.refreshStore.isHydrated || Boolean(cachedRefresh && cachedRefresh.taskKind !== "media")
    const maybeDownSub = ext === "srt" || ext === "vtt" || ext === "txt"
    const normalCapture =
      this.forceCaptureHeld || (!AdmRules.isExcludedUrl(url, this.excludedDomains) && this.captureExtensions.has(ext))

    if (
      this.mode === "disconnected" ||
      !this.captureEnabled ||
      this.altSuppressed ||
      (!mayMatchRefresh && !normalCapture && !maybeDownSub)
    ) {
      resumeBrowserDownload(item.id, suggest)
      return false
    }

    ;(async () => {
      try {
        await this.storageReady
        if (!this.captureEnabled) {
          resumeBrowserDownload(item.id, suggest)
          return
        }
        const downSubHit = maybeDownSub ? await this.subtitles.matchDownSubDownload(item) : { matched: false }
        const activeRefresh = await this.refreshStore.getActive()
        const matchedRefresh = AdmRefreshSession.matchesRefreshCapture(activeRefresh, url, item.referrer || null, null)
        if (!matchedRefresh && !normalCapture && !downSubHit.matched) {
          resumeBrowserDownload(item.id, suggest)
          return
        }
        const [cookies, proxyOverride] = await Promise.all([
          collectBrowserCookies(url),
          AdmProxy.detectProxyOverrideForUrl(url),
        ])
        const postEntry = this.postCache.consume(item.url, item.finalUrl)
        if (matchedRefresh && activeRefresh) {
          const accepted = await AdmRefreshSession.tryCompleteFileRefresh(this.refreshStore, activeRefresh, item, {
            url,
            cookies,
            postEntry,
            userAgent: navigator.userAgent,
            requestFn: (b, t) => this.request(b, t),
          })
          if (accepted) {
            cancelAndEraseBrowserDownload(item.id)
            return
          }
          if (!normalCapture && !downSubHit.matched) {
            resumeBrowserDownload(item.id, suggest)
            return
          }
        }
        const effItem = downSubHit.matched ? { ...item, filename: downSubHit.filename } : item
        const payload = buildOfferDownloadPayload(effItem, {
          cookies,
          proxyOverride,
          postEntry,
          userAgent: navigator.userAgent,
        })
        if (downSubHit.matched && downSubHit.saveDir) {
          payload.headers = { ...payload.headers, "X-ADM-Save-Dir": downSubHit.saveDir }
        }
        const decision = await this.request(payload, 5000)
        if (decision.type === "download_decision" && decision.accepted) {
          cancelAndEraseBrowserDownload(item.id)
          return
        }
        if (decision.type === "download_decision" && decision.pending_confirmation && decision.offer_id) {
          this.offerManager.track(decision.offer_id, item, suggest, 5 * 60 * 1000)
          return
        }
      } catch {}
      resumeBrowserDownload(item.id, suggest)
    })()

    return true
  }

  onHeadersReceived(details) {
    if (details.tabId < 0 || (details.statusCode !== 200 && details.statusCode !== 206)) return
    this.subtitles.onHeadersReceived(details)
    const ctHeader = details.responseHeaders?.find((h) => h.name.toLowerCase() === "content-type")
    const sizeBytes = AdmMediaFilter.parseContentLengthFromHeaders(details.responseHeaders)
    const classified = AdmStreamPairing.classifySniffedCandidate(
      details.url,
      ctHeader?.value || "",
      "",
      this.mediaPanel,
      sizeBytes,
      AdmMediaFilter,
    )
    if (!classified) return
    this.recordMedia(details.tabId, {
      mediaUrl: classified.mediaUrl || details.url,
      mediaKind: classified.kind,
      mime: (ctHeader?.value || "").trim().toLowerCase(),
      pageUrl: details.initiator || "",
      pageTitle: "",
      label: classified.trackMeta?.label || null,
      trackMeta: classified.trackMeta || null,
      trackRole: classified.trackMeta?.role || null,
      detectedAt: Date.now(),
      isDrmHint: classified.isDrmHint,
      isLive: classified.isLive,
      sizeBytes: classified.sizeBytes,
    })
  }

  async recordMedia(tabId, entry) {
    if (tabId < 0) return
    const norm = AdmStreamPairing.normalizeStreamUrl(entry.mediaUrl)
    entry.mediaUrl = norm.canonicalUrl || entry.mediaUrl
    if (entry.sizeBytes == null && norm.sizeHint != null) entry.sizeBytes = norm.sizeHint
    if (!entry.detectedAt) entry.detectedAt = Date.now()
    await enrichMediaEntryWithTab(tabId, entry)
    const merged = mergeTabMediaEntry(this.tabMedia, tabId, entry)
    const repaired = AdmStreamPairing.pairTabMediaEntries(this.tabMedia.get(tabId)?.values())
    const toBroadcast = new Map()
    if (merged.changed) toBroadcast.set(merged.entry.mediaUrl, merged.entry)
    for (const item of repaired) toBroadcast.set(item.mediaUrl, item)
    for (const item of toBroadcast.values()) {
      chrome.tabs.sendMessage(tabId, { kind: "tab_media_detected", entry: item }).catch(() => {})
    }
    if (!merged.isNew) return

    if (
      this.mode !== "disconnected" &&
      (await AdmRefreshSession.tryCompleteMediaRefresh(this.refreshStore, entry, {
        userAgent: navigator.userAgent,
        requestFn: (b, t) => this.request(b, t),
        collectCookiesFn: collectBrowserCookies,
      }))
    ) {
      return
    }

    if (this.mode !== "disconnected") {
      this.request({
        type: "media_detected",
        tab_id: tabId,
        page_url: entry.pageUrl || "",
        page_title: entry.pageTitle || null,
        media_url: entry.mediaUrl,
        media_kind: entry.mediaKind,
        mime: entry.mime || null,
        manifest_preview: entry.preview || null,
      }).catch(() => {})
    }
  }
}

new AdmBridge()
