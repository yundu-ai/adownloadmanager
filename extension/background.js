// ADM MV3 Background Service Worker
// Dual-channel IPC client:
//   1. Primary: Local WebSocket (ws://127.0.0.1:17890, subprotocol "adm.v1")
//   2. Fallback / Auto-Launch: Native Messaging ("com.adm.downloader") -> adm-native-host -> Named Pipe -> adm-daemon

importScripts("post_cache.js");

const DEFAULT_WS_URL = "ws://127.0.0.1:17890";
const NATIVE_HOST = "com.adm.downloader";
const MEDIA_MIME_MAP = {
  "application/vnd.apple.mpegurl": "hls",
  "application/x-mpegurl": "hls",
  "application/dash+xml": "dash",
  "video/mp4": "mp4",
  "video/webm": "webm",
};

class AdmBridge {
  constructor() {
    this.mode = "disconnected"; // "ws" | "native" | "disconnected"
    this.ws = null;
    this.port = null;
    this.seq = 1;
    this.pending = new Map(); // seq -> { resolve, reject, timer }
    this.authToken = null;
    this.wsUrl = DEFAULT_WS_URL;
    this.captureExtensions = new Set([
      "zip", "rar", "7z", "exe", "msi", "iso", "mp4", "mkv", "webm", "mp3", "pdf", "bin",
    ]);
    this.excludedDomains = new Set();
    this.altSuppressed = false;
    this.pausedDownloads = new Map(); // downloadId -> { suggest, item }
    this.pendingOffers = new Map(); // offerId -> { item, suggest, timer }
    this.postCache = new PostRequestCache();
    this.tabMedia = new Map(); // tabId -> Map<mediaUrl, entry>
    this.tasks = new Map(); // taskId -> TaskStatusDto
    this.keepaliveTimer = null;

    this.setupListeners();
    this.connect();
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

    // Context menu: "Download with ADM"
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
        });
        return false;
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
            });
            sendResponse({ ok: true, res });
          } catch (err) {
            sendResponse({ ok: false, error: String(err) });
          }
        })();
        return true;
      }
      if (msg.kind === "popup_reconnect") {
        this.connect();
        sendResponse({ ok: true });
        return false;
      }
      return false;
    });
  }

  // ---- Dual-Channel Connection State Machine ----

  async connect() {
    this.disconnect();
    const wsOk = await this.tryWebSocket(1500);
    if (wsOk) return;
    this.connectNativeFallback();
  }

  tryWebSocket(timeoutMs) {
    return new Promise((resolve) => {
      const url = this.authToken
        ? `${this.wsUrl}/?token=${encodeURIComponent(this.authToken)}`
        : this.wsUrl;
      let settled = false;
      const done = (ok) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolve(ok);
      };

      let ws;
      try {
        ws = new WebSocket(url, "adm.v1");
      } catch {
        return done(false);
      }

      const timer = setTimeout(() => {
        try { ws.close(); } catch {}
        done(false);
      }, timeoutMs);

      ws.onopen = () => {
        this.ws = ws;
        this.mode = "ws";
        this.onConnected();
        done(true);
      };
      ws.onmessage = (ev) => {
        try {
          this.onEnvelope(JSON.parse(ev.data));
        } catch {}
      };
      ws.onerror = () => done(false);
      ws.onclose = () => {
        if (this.ws === ws) {
          this.ws = null;
          this.mode = "disconnected";
          this.rejectAllPending("ws closed");
          this.scheduleReconnect();
        }
      };
    });
  }

  connectNativeFallback() {
    try {
      const port = chrome.runtime.connectNative(NATIVE_HOST);
      this.port = port;
      this.mode = "native";
      port.onMessage.addListener((env) => this.onEnvelope(env));
      port.onDisconnect.addListener(() => {
        if (this.port === port) {
          this.port = null;
          this.mode = "disconnected";
          this.rejectAllPending("native host disconnected");
          this.scheduleReconnect();
        }
      });
      this.onConnected();
    } catch {
      this.mode = "disconnected";
      this.scheduleReconnect();
    }
  }

  disconnect() {
    if (this.keepaliveTimer) {
      clearInterval(this.keepaliveTimer);
      this.keepaliveTimer = null;
    }
    if (this.ws) {
      try { this.ws.close(); } catch {}
      this.ws = null;
    }
    if (this.port) {
      try { this.port.disconnect(); } catch {}
      this.port = null;
    }
    this.mode = "disconnected";
  }

  scheduleReconnect() {
    setTimeout(() => {
      if (this.mode === "disconnected") this.connect();
    }, 5000);
  }

  async onConnected() {
    try {
      const welcome = await this.request({
        type: "hello",
        client_version: chrome.runtime.getManifest().version,
        browser: navigator.userAgent.includes("Edg/") ? "edge" : "chrome",
        auth_token: this.authToken,
      });
      if (welcome.type === "welcome") {
        this.authToken = welcome.auth_token;
        this.wsUrl = welcome.ws_url || DEFAULT_WS_URL;
        this.captureExtensions = new Set(welcome.capture_extensions || []);
        this.excludedDomains = new Set(welcome.excluded_domains || []);
      }
      const list = await this.request({ type: "list_tasks" });
      if (list.type === "task_list") {
        for (const t of list.tasks) this.tasks.set(t.task_id, t);
      }
    } catch {}

    this.keepaliveTimer = setInterval(() => {
      if (this.mode !== "disconnected") {
        this.request({ type: "ping" }, 4000).catch(() => {});
      }
    }, 15000);
  }

  request(body, timeoutMs = 5000) {
    return new Promise((resolve, reject) => {
      if (this.mode === "disconnected") {
        return reject(new Error("ADM daemon disconnected"));
      }
      const seq = this.seq++;
      const env = { seq, ...body };
      const timer = setTimeout(() => {
        this.pending.delete(seq);
        reject(new Error(`IPC timeout for seq ${seq}`));
      }, timeoutMs);
      this.pending.set(seq, { resolve, reject, timer });

      try {
        if (this.mode === "ws" && this.ws?.readyState === WebSocket.OPEN) {
          this.ws.send(JSON.stringify(env));
        } else if (this.mode === "native" && this.port) {
          this.port.postMessage(env);
        } else {
          throw new Error("transport not ready");
        }
      } catch (err) {
        clearTimeout(timer);
        this.pending.delete(seq);
        reject(err);
      }
    });
  }

  onEnvelope(env) {
    if (!env) return;
    if (env.reply_to != null && this.pending.has(env.reply_to)) {
      const p = this.pending.get(env.reply_to);
      this.pending.delete(env.reply_to);
      clearTimeout(p.timer);
      p.resolve(env);
      return;
    }
    if (env.type === "task_progress") {
      this.tasks.set(env.task_id, env);
      return;
    }
    if (env.type === "download_offer_resolved") {
      this.resolvePendingOffer(env.offer_id, !!env.accepted);
    }
  }

  resolvePendingOffer(offerId, accepted) {
    const entry = this.pendingOffers.get(offerId);
    if (!entry) return;
    this.pendingOffers.delete(offerId);
    clearTimeout(entry.timer);
    if (accepted) {
      chrome.downloads.cancel(entry.item.id, () => void chrome.runtime.lastError);
      chrome.downloads.erase({ id: entry.item.id }, () => void chrome.runtime.lastError);
    } else {
      entry.suggest();
      chrome.downloads.resume(entry.item.id, () => void chrome.runtime.lastError);
    }
  }

  rejectAllPending(reason) {
    for (const [, p] of this.pending) {
      clearTimeout(p.timer);
      p.reject(new Error(reason));
    }
    this.pending.clear();
    for (const [offerId] of Array.from(this.pendingOffers.entries())) {
      this.resolvePendingOffer(offerId, false);
    }
  }

  // ---- MV3 Download Interception (Pause -> Offer -> Cancel / Resume) ----

  onDownloadCreated(item) {
    if (this.mode === "disconnected" || this.altSuppressed) return;
    const url = item.finalUrl || item.url;
    if (!url || !/^https?:\/\//i.test(url)) return;
    // Immediately pause browser download while ADM decides in onDeterminingFilename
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

    const shouldCapture =
      this.mode !== "disconnected" &&
      !this.altSuppressed &&
      !this.excludedDomains.has(host) &&
      this.captureExtensions.has(ext);

    if (!shouldCapture) {
      suggest();
      chrome.downloads.resume(item.id, () => void chrome.runtime.lastError);
      return false;
    }

    (async () => {
      try {
        const cookies = await this.collectCookies(url);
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
          const offerId = decision.offer_id;
          const timer = setTimeout(() => {
            this.resolvePendingOffer(offerId, false);
          }, 5 * 60 * 1000);
          this.pendingOffers.set(offerId, { item, suggest, timer });
          return;
        }
      } catch {}
      // Fallback: hand back to Chrome cleanly
      suggest();
      chrome.downloads.resume(item.id, () => void chrome.runtime.lastError);
    })();

    return true; // keep `suggest` callback valid asynchronously
  }

  // ---- Media Sniffing ----

  onHeadersReceived(details) {
    if (details.tabId < 0 || (details.statusCode !== 200 && details.statusCode !== 206)) return;
    const ctHeader = details.responseHeaders?.find(
      (h) => h.name.toLowerCase() === "content-type"
    );
    const mime = (ctHeader?.value || "").split(";")[0].trim().toLowerCase();
    let mediaKind = MEDIA_MIME_MAP[mime] || null;
    if (!mediaKind && /\.m3u8(\?|$)/i.test(details.url)) mediaKind = "hls";
    if (!mediaKind && /\.mpd(\?|$)/i.test(details.url)) mediaKind = "dash";
    if (!mediaKind) return;

    this.recordMedia(details.tabId, {
      mediaUrl: details.url,
      mediaKind,
      mime,
      pageUrl: details.initiator || "",
      pageTitle: "",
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

function sanitizeTitleFilename(title) {
  const cleaned = String(title || "")
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, "_")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^\.+|\.+$/g, "")
    .slice(0, 160);
  if (!cleaned) return "";
  return /\.(mp4|mkv)$/i.test(cleaned) ? cleaned : `${cleaned}.mp4`;
}

function extractExtension(nameOrUrl) {
  const clean = String(nameOrUrl || "").split("?")[0].split("#")[0];
  const last = clean.split(/[\\/]/).pop() || "";
  const dot = last.lastIndexOf(".");
  return dot > 0 ? last.slice(dot + 1).toLowerCase() : "";
}

new AdmBridge();
