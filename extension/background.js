// ADM MV3 Background Script (shared across Chromium Service Worker & Firefox MV3 background.scripts).
if (typeof importScripts === "function") {
  importScripts(
    "post_cache.js",
    "offer_manager.js",
    "rules_engine.js",
    "bulk_capture.js",
    "proxy_helper.js",
    "ipc_transport.js"
  );
}

const DEFAULT_WS_URL = "ws://127.0.0.1:17890";
const NATIVE_HOST = "com.adm.downloader";

class AdmBridge {
  constructor() {
    this.captureExtensions = new Set([
      "zip", "rar", "7z", "exe", "msi", "iso", "mp4", "mkv", "webm", "mp3", "pdf", "bin",
    ]);
    this.excludedDomains = [];
    this.siteRules = [];
    this.mediaAutoBestQuality = false;
    this.forceCaptureHotkey = "Alt+Shift";
    this.bypassCaptureHotkey = "Alt";
    this.mediaPanel = null;
    this.captureEnabled = true;
    this.altSuppressed = false;
    this.forceCaptureHeld = false;
    this.refreshSession = null; // { taskId, taskKind, referer, timer }
    this.pausedDownloads = new Map();
    this.bulkSessions = new Map();
    this.offerManager = new PendingOfferManager((offerId) => {
      this.request({ type: "respond_download_offer", offer_id: offerId, action: "reject" }).catch(() => {});
    });
    this.postCache = new PostRequestCache();
    this.tabMedia = new Map();
    this.tasks = new Map();

    this.storageReady = loadCaptureEnabled().then((enabled) => {
      this.captureEnabled = enabled;
      updateCaptureBadge(enabled);
    });

    this.transport = new AdmIpcTransport({
      defaultWsUrl: DEFAULT_WS_URL,
      nativeHost: NATIVE_HOST,
      onEnvelope: (env) => this.onEnvelope(env),
      onConnected: () => this.onConnected(),
      onDisconnect: () => this.offerManager.releaseAllToBrowser(),
    });

    this.setupListeners();
    this.transport.connect();
  }

  get mode() {
    return this.transport.mode;
  }

  request(body, timeoutMs = 5000) {
    return this.transport.request(body, timeoutMs);
  }

  setupListeners() {
    chrome.downloads.onCreated.addListener((item) => this.onDownloadCreated(item));
    if (chrome.downloads.onDeterminingFilename) {
      chrome.downloads.onDeterminingFilename.addListener((item, suggest) =>
        this.decideDownload(item, suggest)
      );
    }

    chrome.webRequest.onBeforeRequest.addListener(
      (details) => this.postCache.record(details),
      { urls: ["<all_urls>"] },
      ["requestBody"]
    );
    chrome.webRequest.onBeforeSendHeaders.addListener(
      (details) => this.postCache.attachContentType(details),
      { urls: ["<all_urls>"] },
      ["requestHeaders"]
    );
    chrome.webRequest.onHeadersReceived.addListener(
      (details) => this.onHeadersReceived(details),
      { urls: ["<all_urls>"] },
      ["responseHeaders"]
    );

    chrome.runtime.onInstalled.addListener(() => registerAdmContextMenus());
    chrome.contextMenus.onClicked.addListener((info, tab) => this.onContextMenuClick(info, tab));
    chrome.tabs.onRemoved.addListener((tabId) => this.tabMedia.delete(tabId));
    chrome.runtime.onMessage.addListener((msg, sender, sendResponse) =>
      this.handleRuntimeMessage(msg, sender, sendResponse)
    );
  }

  async onContextMenuClick(info, tab) {
    if (info.menuItemId === "adm-download-link") {
      const targetUrl = info.linkUrl || info.srcUrl;
      if (targetUrl) await this.sendManualOffer(targetUrl, info.pageUrl || tab?.url || null);
      return;
    }
    if (
      (info.menuItemId === "adm-download-selection" || info.menuItemId === "adm-download-all-links") &&
      tab?.id != null
    ) {
      const scope = info.menuItemId === "adm-download-selection" ? "selection" : "all";
      await openBulkPickerForTab(tab, scope, info.frameId, this.bulkSessions);
    }
  }

  async sendManualOffer(targetUrl, referer) {
    const [cookies, proxyOverride] = await Promise.all([
      collectBrowserCookies(targetUrl),
      AdmProxy.detectProxyOverrideForUrl(targetUrl),
    ]);
    await this.request({
      type: "offer_download",
      browser_download_id: null,
      url: targetUrl,
      referer: referer || null,
      cookies,
      user_agent: navigator.userAgent,
      proxy_override: proxyOverride,
    }).catch(() => {});
  }

  handleRuntimeMessage(msg, sender, sendResponse) {
    if (msg.kind === "modifier_state") {
      this.altSuppressed = !!msg.suppressed;
      this.forceCaptureHeld = !!msg.forced;
      return false;
    }
    if (msg.kind === "force_capture_link" && msg.url) {
      this.sendManualOffer(msg.url, msg.referer || sender.tab?.url || null);
      return false;
    }
    if (msg.kind === "media_sniffed") {
      this.recordMedia(sender.tab?.id ?? -1, {
        mediaUrl: msg.mediaUrl,
        mediaKind: msg.mediaKind,
        pageUrl: msg.pageUrl,
        pageTitle: msg.pageTitle,
        preview: msg.preview,
        isDrmHint: !!msg.isDrmHint,
      });
      return false;
    }
    if (msg.kind === "get_site_rules") {
      sendResponse({
        siteRules: this.siteRules,
        mediaAutoBestQuality: this.mediaAutoBestQuality,
        forceCaptureHotkey: this.forceCaptureHotkey,
        bypassCaptureHotkey: this.bypassCaptureHotkey,
        mediaPanel: this.mediaPanel,
      });
      return false;
    }
    if (msg.kind === "get_bulk_session") {
      this.handleGetBulkSession(msg.sessionId, sendResponse);
      return true;
    }
    if (msg.kind === "submit_bulk_links") {
      this.handleSubmitBulkLinks(msg, sendResponse);
      return true;
    }
    if (msg.kind === "probe_media_for_panel") {
      this.handleProbeMedia(msg, sendResponse);
      return true;
    }
    if (msg.kind === "popup_state") {
      this.storageReady.then(() =>
        sendResponse({
          mode: this.mode,
          captureEnabled: this.captureEnabled,
          tasks: Array.from(this.tasks.values()),
          media: Array.from(this.tabMedia.get(msg.tabId)?.values() || []),
        })
      );
      return true;
    }
    if (msg.kind === "popup_set_capture_enabled") {
      saveCaptureEnabled(msg.enabled).then((enabled) => {
        this.captureEnabled = enabled;
        updateCaptureBadge(enabled);
        sendResponse({ ok: true, captureEnabled: enabled });
      });
      return true;
    }
    if (msg.kind === "popup_download_media") {
      this.handleDownloadMedia(msg, sendResponse);
      return true;
    }
    if (msg.kind === "popup_reconnect") {
      this.transport.connect();
      sendResponse({ ok: true });
      return false;
    }
    return false;
  }

  async handleGetBulkSession(sessionId, sendResponse) {
    const sess = this.bulkSessions.get(sessionId);
    if (!sess) return sendResponse({ ok: false });
    let queues = [{ queue_id: "main", name: "Main Queue" }];
    try {
      const qResp = await this.request({ type: "list_queues" }, 3000);
      if (qResp.type === "queue_list" && Array.isArray(qResp.queues)) queues = qResp.queues;
    } catch {}
    sendResponse({ ok: true, ...sess, queues });
  }

  async handleSubmitBulkLinks(msg, sendResponse) {
    try {
      const enriched = await Promise.all(
        (msg.links || []).map(async (link) => ({
          ...link,
          cookies: link?.url ? await collectBrowserCookies(link.url) : null,
        }))
      );
      const batchMsg = AdmBulk.buildBatchSubmitMessage(enriched, {
        queueId: msg.queueId,
        referer: msg.pageUrl,
        cookies: null,
        userAgent: navigator.userAgent,
      });
      const res = await this.request(batchMsg, 8000);
      sendResponse({ ok: res.type === "batch_download_result", acceptedCount: res.accepted_count || 0 });
    } catch (err) {
      sendResponse({ ok: false, error: String(err) });
    }
  }

  async handleProbeMedia(msg, sendResponse) {
    try {
      const headers = await buildMediaRequestHeaders(msg.mediaUrl, msg.pageUrl);
      const reply = await this.request(
        { type: "probe_media", manifest_url: msg.mediaUrl, headers, page_title: msg.pageTitle || null },
        8000
      );
      sendResponse(
        reply.type === "media_probe_result"
          ? { ok: true, result: reply.result }
          : { ok: false, error: reply.message || "probe failed" }
      );
    } catch (err) {
      sendResponse({ ok: false, error: String(err) });
    }
  }

  async handleDownloadMedia(msg, sendResponse) {
    try {
      const [headers, proxyOverride] = await Promise.all([
        buildMediaRequestHeaders(msg.mediaUrl, msg.pageUrl),
        AdmProxy.detectProxyOverrideForUrl(msg.mediaUrl),
      ]);
      const titleName = sanitizeTitleFilename(msg.filename || msg.pageTitle || "");
      const res = await this.request({
        type: "download_media",
        manifest_url: msg.mediaUrl,
        filename: titleName || null,
        headers,
        selection: msg.selection || null,
        proxy_override: proxyOverride,
      });
      sendResponse({ ok: true, res });
    } catch (err) {
      sendResponse({ ok: false, error: String(err) });
    }
  }

  async onConnected() {
    try {
      const browser = AdmRules.detectBrowserName(navigator.userAgent || "", Boolean(navigator.brave));
      const welcome = await this.request({
        type: "hello",
        client_version: chrome.runtime.getManifest().version,
        browser,
        auth_token: this.transport.authToken,
      });
      if (welcome.type === "welcome") {
        this.transport.authToken = welcome.auth_token;
        this.transport.wsUrl = welcome.ws_url || DEFAULT_WS_URL;
        AdmRules.applyConfigUpdate(this, welcome);
        this.broadcastSiteRulesToTabs();
      }
      const list = await this.request({ type: "list_tasks" });
      if (list.type === "task_list") {
        for (const t of list.tasks) this.tasks.set(t.task_id, t);
      }
    } catch {}
  }

  onEnvelope(env) {
    if (!env) return;
    if (env.type === "task_progress") {
      this.tasks.set(env.task_id, env);
    } else if (env.type === "download_offer_resolved") {
      this.offerManager.resolve(env.offer_id, !!env.accepted);
    } else if (env.type === "config_updated") {
      AdmRules.applyConfigUpdate(this, env);
      this.broadcastSiteRulesToTabs();
    } else if (env.type === "address_refresh_started") {
      this.startRefreshSession(env);
    } else if (env.type === "address_refresh_ended") {
      this.clearRefreshSession();
    }
  }

  startRefreshSession(env) {
    this.clearRefreshSession();
    const timer = setTimeout(() => this.clearRefreshSession(), 5 * 60 * 1000);
    this.refreshSession = {
      taskId: env.task_id,
      taskKind: env.task_kind || "file",
      referer: env.referer || null,
      timer,
    };
    if (env.referer && /^https?:\/\//i.test(env.referer)) {
      try { chrome.tabs.create({ url: env.referer }); } catch {}
    }
  }

  clearRefreshSession() {
    if (this.refreshSession?.timer) clearTimeout(this.refreshSession.timer);
    this.refreshSession = null;
  }

  broadcastSiteRulesToTabs() {
    broadcastConfigToAllTabs({
      kind: "site_rules_updated",
      siteRules: this.siteRules,
      mediaAutoBestQuality: this.mediaAutoBestQuality,
      forceCaptureHotkey: this.forceCaptureHotkey,
      bypassCaptureHotkey: this.bypassCaptureHotkey,
      mediaPanel: this.mediaPanel,
    });
  }

  onDownloadCreated(item) {
    if (this.mode === "disconnected" || !this.captureEnabled || this.altSuppressed) return;
    const url = item.finalUrl || item.url;
    if (!url || !/^https?:\/\//i.test(url)) return;
    this.pausedDownloads.set(item.id, { item });
    chrome.downloads.pause(item.id, () => {
      void chrome.runtime.lastError;
      if (!chrome.downloads.onDeterminingFilename) {
        this.decideDownload(item, () => {});
      }
    });
  }

  decideDownload(item, suggest) {
    if (!this.pausedDownloads.has(item.id)) return false;
    this.pausedDownloads.delete(item.id);

    const url = item.finalUrl || item.url;
    const ext = extractExtension(item.filename || url);
    const inRefreshMode = this.refreshSession && this.refreshSession.taskKind !== "media";
    const shouldCapture =
      this.mode !== "disconnected" &&
      this.captureEnabled &&
      !this.altSuppressed &&
      (inRefreshMode ||
        this.forceCaptureHeld ||
        (!AdmRules.isExcludedUrl(url, this.excludedDomains) &&
          this.captureExtensions.has(ext)));

    if (!shouldCapture) {
      resumeBrowserDownload(item.id, suggest);
      return false;
    }

    (async () => {
      try {
        await this.storageReady;
        if (!this.captureEnabled) {
          resumeBrowserDownload(item.id, suggest);
          return;
        }
        const [cookies, proxyOverride] = await Promise.all([
          collectBrowserCookies(url),
          AdmProxy.detectProxyOverrideForUrl(url),
        ]);
        if (inRefreshMode && this.refreshSession) {
          const decision = await this.request(
            {
              type: "complete_address_refresh",
              task_id: this.refreshSession.taskId,
              new_url: url,
              referer: item.referrer || null,
              cookies,
              user_agent: navigator.userAgent,
              headers: {},
            },
            5000
          );
          if (decision.type === "download_decision" && decision.accepted) {
            this.clearRefreshSession();
            cancelAndEraseBrowserDownload(item.id);
            return;
          }
        }
        const postEntry = this.postCache.consume(item.url, item.finalUrl);
        const payload = buildOfferDownloadPayload(item, {
          cookies,
          proxyOverride,
          postEntry,
          userAgent: navigator.userAgent,
        });
        const decision = await this.request(payload, 5000);
        if (decision.type === "download_decision" && decision.accepted) {
          cancelAndEraseBrowserDownload(item.id);
          return;
        }
        if (decision.type === "download_decision" && decision.pending_confirmation && decision.offer_id) {
          this.offerManager.track(decision.offer_id, item, suggest, 5 * 60 * 1000);
          return;
        }
      } catch {}
      resumeBrowserDownload(item.id, suggest);
    })();

    return true;
  }

  onHeadersReceived(details) {
    if (details.tabId < 0 || (details.statusCode !== 200 && details.statusCode !== 206)) return;
    const ctHeader = details.responseHeaders?.find((h) => h.name.toLowerCase() === "content-type");
    const classified = AdmRules.classifyMediaResponse(details.url, ctHeader?.value || "", "");
    if (!classified) return;
    this.recordMedia(details.tabId, {
      mediaUrl: details.url,
      mediaKind: classified.kind,
      mime: (ctHeader?.value || "").split(";")[0].trim().toLowerCase(),
      pageUrl: details.initiator || "",
      pageTitle: "",
      isDrmHint: classified.isDrmHint,
    });
  }

  async recordMedia(tabId, entry) {
    if (tabId < 0) return;
    if (!this.tabMedia.has(tabId)) this.tabMedia.set(tabId, new Map());
    const map = this.tabMedia.get(tabId);
    await enrichMediaEntryWithTab(tabId, entry);
    const existing = map.get(entry.mediaUrl);
    if (existing) {
      if (!existing.pageTitle && entry.pageTitle) existing.pageTitle = entry.pageTitle;
      if (!existing.pageUrl && entry.pageUrl) existing.pageUrl = entry.pageUrl;
      return;
    }
    map.set(entry.mediaUrl, entry);
    chrome.tabs.sendMessage(tabId, { kind: "tab_media_detected", entry }).catch(() => {});

    if (
      this.mode !== "disconnected" &&
      this.refreshSession &&
      this.refreshSession.taskKind === "media" &&
      (entry.mediaKind === "hls" || entry.mediaKind === "dash")
    ) {
      const taskId = this.refreshSession.taskId;
      const cookies = await collectBrowserCookies(entry.mediaUrl);
      this.clearRefreshSession();
      this.request({
        type: "complete_address_refresh",
        task_id: taskId,
        new_url: entry.mediaUrl,
        referer: entry.pageUrl || null,
        cookies,
        user_agent: navigator.userAgent,
        headers: {},
      }).catch(() => {});
      return;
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
      }).catch(() => {});
    }
  }
}

new AdmBridge();
