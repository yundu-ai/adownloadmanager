// ADM MV3 Background Service Worker
// Connects to adm-daemon via AdmIpcTransport (WebSocket primary + Native Messaging fallback).

importScripts("post_cache.js", "offer_manager.js", "rules_engine.js", "ipc_transport.js");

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
    this.altSuppressed = false;
    this.refreshSession = null; // { taskId, taskKind, referer, timer }
    this.pausedDownloads = new Map(); // downloadId -> { item }
    this.offerManager = new PendingOfferManager((offerId) => {
      this.request({
        type: "respond_download_offer",
        offer_id: offerId,
        action: "reject",
      }).catch(() => {});
    });
    this.postCache = new PostRequestCache();
    this.tabMedia = new Map(); // tabId -> Map<mediaUrl, entry>
    this.tasks = new Map(); // taskId -> TaskStatusDto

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
    chrome.downloads.onDeterminingFilename.addListener((item, suggest) => {
      return this.onDeterminingFilename(item, suggest);
    });

    // Capture POST form/raw bodies in a short-lived cache for POST download takeover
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

    // Passive webRequest header sniffer for HLS / DASH / MP4 streams
    chrome.webRequest.onHeadersReceived.addListener(
      (details) => this.onHeadersReceived(details),
      { urls: ["<all_urls>"] },
      ["responseHeaders"]
    );

    chrome.runtime.onInstalled.addListener(() => {
      chrome.contextMenus.removeAll(() => {
        chrome.contextMenus.create({
          id: "adm-download-link",
          title: chrome.i18n.getMessage("ctx_download_with_adm") || "Download with ADM",
          contexts: ["link", "video", "audio"],
        });
      });
    });

    chrome.contextMenus.onClicked.addListener(async (info, tab) => {
      if (info.menuItemId !== "adm-download-link") return;
      const targetUrl = info.linkUrl || info.srcUrl;
      if (!targetUrl) return;
      const cookies = await this.collectCookies(targetUrl);
      await this.request({
        type: "offer_download",
        browser_download_id: null,
        url: targetUrl,
        referer: info.pageUrl || tab?.url || null,
        cookies,
        user_agent: navigator.userAgent,
      }).catch(() => {});
    });

    chrome.tabs.onRemoved.addListener((tabId) => {
      this.tabMedia.delete(tabId);
    });

    chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
      return this.handleRuntimeMessage(msg, sender, sendResponse);
    });
  }

  handleRuntimeMessage(msg, sender, sendResponse) {
    if (msg.kind === "alt_state") {
      this.altSuppressed = !!msg.held;
      return false;
    }
    if (msg.kind === "media_sniffed") {
      const tabId = sender.tab?.id ?? -1;
      this.recordMedia(tabId, {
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
      });
      return false;
    }
    if (msg.kind === "probe_media_for_panel") {
      (async () => {
        try {
          const headers = { "User-Agent": navigator.userAgent };
          if (msg.pageUrl) headers["Referer"] = msg.pageUrl;
          const cookies = await this.collectCookies(msg.mediaUrl);
          if (cookies) headers["Cookie"] = cookies;
          const reply = await this.request(
            {
              type: "probe_media",
              manifest_url: msg.mediaUrl,
              headers,
              page_title: msg.pageTitle || null,
            },
            8000
          );
          if (reply.type === "media_probe_result") {
            sendResponse({ ok: true, result: reply.result });
          } else {
            sendResponse({ ok: false, error: reply.message || "probe failed" });
          }
        } catch (err) {
          sendResponse({ ok: false, error: String(err) });
        }
      })();
      return true;
    }
    if (msg.kind === "popup_state") {
      const tabId = msg.tabId;
      const mediaList = Array.from(this.tabMedia.get(tabId)?.values() || []);
      sendResponse({
        mode: this.mode,
        tasks: Array.from(this.tasks.values()),
        media: mediaList,
      });
      return false;
    }
    if (msg.kind === "popup_download_media") {
      (async () => {
        try {
          const headers = { "User-Agent": navigator.userAgent };
          if (msg.pageUrl) headers["Referer"] = msg.pageUrl;
          const cookies = await this.collectCookies(msg.mediaUrl);
          if (cookies) headers["Cookie"] = cookies;
          const titleName = sanitizeTitleFilename(msg.filename || msg.pageTitle || "");
          const res = await this.request({
            type: "download_media",
            manifest_url: msg.mediaUrl,
            filename: titleName || null,
            headers,
            selection: msg.selection || null,
          });
          sendResponse({ ok: true, res });
        } catch (err) {
          sendResponse({ ok: false, error: String(err) });
        }
      })();
      return true;
    }
    if (msg.kind === "popup_reconnect") {
      this.transport.connect();
      sendResponse({ ok: true });
      return false;
    }
    return false;
  }

  async onConnected() {
    try {
      const ua = navigator.userAgent || "";
      const browser = ua.includes("Firefox/") ? "firefox" : ua.includes("Edg/") ? "edge" : "chrome";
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
      return;
    }
    if (env.type === "download_offer_resolved") {
      this.offerManager.resolve(env.offer_id, !!env.accepted);
      return;
    }
    if (env.type === "config_updated") {
      AdmRules.applyConfigUpdate(this, env);
      this.broadcastSiteRulesToTabs();
      return;
    }
    if (env.type === "address_refresh_started") {
      this.startRefreshSession(env);
      return;
    }
    if (env.type === "address_refresh_ended") {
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
      try {
        chrome.tabs.create({ url: env.referer });
      } catch {}
    }
  }

  clearRefreshSession() {
    if (this.refreshSession?.timer) {
      clearTimeout(this.refreshSession.timer);
    }
    this.refreshSession = null;
  }

  broadcastSiteRulesToTabs() {
    try {
      chrome.tabs.query({}, (tabs) => {
        for (const tab of tabs || []) {
          if (tab.id != null) {
            chrome.tabs
              .sendMessage(tab.id, {
                kind: "site_rules_updated",
                siteRules: this.siteRules,
                mediaAutoBestQuality: this.mediaAutoBestQuality,
              })
              .catch(() => {});
          }
        }
      });
    } catch {}
  }

  // ---- MV3 Download Interception (Pause -> Offer -> Cancel / Resume) ----

  onDownloadCreated(item) {
    if (this.mode === "disconnected" || this.altSuppressed) return;
    const url = item.finalUrl || item.url;
    if (!url || !/^https?:\/\//i.test(url)) return;
    this.pausedDownloads.set(item.id, { item });
    chrome.downloads.pause(item.id, () => void chrome.runtime.lastError);
  }

  onDeterminingFilename(item, suggest) {
    if (!this.pausedDownloads.has(item.id)) return false;
    this.pausedDownloads.delete(item.id);

    const url = item.finalUrl || item.url;
    const ext = extractExtension(item.filename || url);
    let host = "";
    try { host = new URL(url).hostname.toLowerCase(); } catch {}

    const inRefreshMode =
      this.refreshSession && this.refreshSession.taskKind !== "media";
    const shouldCapture =
      this.mode !== "disconnected" &&
      !this.altSuppressed &&
      (inRefreshMode ||
        (!AdmRules.isExcludedDomain(host, this.excludedDomains) &&
          this.captureExtensions.has(ext)));

    if (!shouldCapture) {
      suggest();
      chrome.downloads.resume(item.id, () => void chrome.runtime.lastError);
      return false;
    }

    (async () => {
      try {
        const cookies = await this.collectCookies(url);
        if (inRefreshMode && this.refreshSession) {
          const taskId = this.refreshSession.taskId;
          const decision = await this.request(
            {
              type: "complete_address_refresh",
              task_id: taskId,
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
            chrome.downloads.cancel(item.id, () => void chrome.runtime.lastError);
            chrome.downloads.erase({ id: item.id }, () => void chrome.runtime.lastError);
            return;
          }
        }
        const postEntry = this.postCache.consume(item.url, item.finalUrl);
        const extraHeaders = {};
        if (postEntry?.contentType) {
          extraHeaders["Content-Type"] = postEntry.contentType;
        }
        const decision = await this.request(
          {
            type: "offer_download",
            browser_download_id: item.id,
            url: item.url,
            final_url: item.finalUrl || null,
            filename: item.filename || null,
            mime: item.mime || null,
            file_size: item.fileSize > 0 ? item.fileSize : null,
            referer: item.referrer || null,
            cookies,
            user_agent: navigator.userAgent,
            headers: extraHeaders,
            method: postEntry ? postEntry.method : null,
            post_body_b64: postEntry ? postEntry.postBodyB64 : null,
          },
          5000
        );

        if (decision.type === "download_decision" && decision.accepted) {
          chrome.downloads.cancel(item.id, () => void chrome.runtime.lastError);
          chrome.downloads.erase({ id: item.id }, () => void chrome.runtime.lastError);
          return;
        }
        if (
          decision.type === "download_decision" &&
          decision.pending_confirmation &&
          decision.offer_id
        ) {
          this.offerManager.track(decision.offer_id, item, suggest, 5 * 60 * 1000);
          return;
        }
      } catch {}
      suggest();
      chrome.downloads.resume(item.id, () => void chrome.runtime.lastError);
    })();

    return true;
  }

  // ---- Media Sniffing ----

  onHeadersReceived(details) {
    if (details.tabId < 0 || (details.statusCode !== 200 && details.statusCode !== 206)) return;
    const ctHeader = details.responseHeaders?.find(
      (h) => h.name.toLowerCase() === "content-type"
    );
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
    if (!entry.pageTitle || !entry.pageUrl) {
      try {
        const tab = await chrome.tabs.get(tabId);
        if (tab) {
          if (!entry.pageTitle && tab.title) entry.pageTitle = tab.title;
          if (!entry.pageUrl && tab.url) entry.pageUrl = tab.url;
        }
      } catch {}
    }
    const existing = map.get(entry.mediaUrl);
    if (existing) {
      if (!existing.pageTitle && entry.pageTitle) existing.pageTitle = entry.pageTitle;
      if (!existing.pageUrl && entry.pageUrl) existing.pageUrl = entry.pageUrl;
      return;
    }
    map.set(entry.mediaUrl, entry);

    chrome.tabs
      .sendMessage(tabId, { kind: "tab_media_detected", entry })
      .catch(() => {});

    // If waiting for a refreshed Media Stream address, route directly back to the original task.
    if (
      this.mode !== "disconnected" &&
      this.refreshSession &&
      this.refreshSession.taskKind === "media" &&
      (entry.mediaKind === "hls" || entry.mediaKind === "dash")
    ) {
      const taskId = this.refreshSession.taskId;
      const cookies = await this.collectCookies(entry.mediaUrl);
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

  async collectCookies(url) {
    try {
      const list = await chrome.cookies.getAll({ url });
      if (!list || !list.length) return null;
      return list.map((c) => `${c.name}=${c.value}`).join("; ");
    } catch {
      return null;
    }
  }
}

new AdmBridge();
