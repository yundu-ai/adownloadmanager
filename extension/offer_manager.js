// Pending Download Offer tracker & filename helpers for ADM browser extension.

class PendingOfferManager {
  constructor(onTimeout) {
    this.offers = new Map(); // offerId -> { item, suggest, timer }
    this.onTimeout = onTimeout;
  }

  track(offerId, item, suggest, timeoutMs = 5 * 60 * 1000) {
    const timer = setTimeout(() => {
      if (this.resolve(offerId, false) && typeof this.onTimeout === "function") {
        this.onTimeout(offerId);
      }
    }, timeoutMs);
    this.offers.set(offerId, { item, suggest, timer });
  }

  resolve(offerId, accepted) {
    const entry = this.offers.get(offerId);
    if (!entry) return false;
    this.offers.delete(offerId);
    clearTimeout(entry.timer);
    if (accepted) {
      cancelAndEraseBrowserDownload(entry.item.id);
    } else {
      resumeBrowserDownload(entry.item.id, entry.suggest);
    }
    return true;
  }

  releaseAllToBrowser() {
    for (const offerId of Array.from(this.offers.keys())) {
      this.resolve(offerId, false);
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

function registerAdmContextMenus() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "adm-download-link",
      title: chrome.i18n.getMessage("ctx_download_with_adm") || "Download with ADM",
      contexts: ["link", "video", "audio"],
    });
    chrome.contextMenus.create({
      id: "adm-download-selection",
      title: chrome.i18n.getMessage("ctx_download_selection") || "Download selected links with ADM",
      contexts: ["selection"],
    });
    chrome.contextMenus.create({
      id: "adm-download-all-links",
      title: chrome.i18n.getMessage("ctx_download_all_links") || "Download all links on this page with ADM",
      contexts: ["page", "frame", "link", "selection"],
    });
  });
}

async function collectBrowserCookies(url) {
  try {
    const list = await chrome.cookies.getAll({ url });
    if (!list || !list.length) return null;
    return list.map((c) => `${c.name}=${c.value}`).join("; ");
  } catch {
    return null;
  }
}

async function buildMediaRequestHeaders(mediaUrl, pageUrl) {
  const headers = { "User-Agent": navigator.userAgent };
  if (pageUrl) headers["Referer"] = pageUrl;
  const cookies = await collectBrowserCookies(mediaUrl);
  if (cookies) headers["Cookie"] = cookies;
  return headers;
}

const CAPTURE_ENABLED_STORAGE_KEY = "captureEnabled";

function normalizeCaptureEnabled(value) {
  return value !== false;
}

async function loadCaptureEnabled(storageArea) {
  try {
    const area = storageArea || (typeof chrome !== "undefined" ? chrome?.storage?.local : null);
    if (!area?.get) return true;
    const res = await area.get({ [CAPTURE_ENABLED_STORAGE_KEY]: true });
    return normalizeCaptureEnabled(res?.[CAPTURE_ENABLED_STORAGE_KEY]);
  } catch {
    return true;
  }
}

async function saveCaptureEnabled(enabled, storageArea) {
  const normalized = normalizeCaptureEnabled(enabled);
  try {
    const area = storageArea || (typeof chrome !== "undefined" ? chrome?.storage?.local : null);
    if (area?.set) {
      await area.set({ [CAPTURE_ENABLED_STORAGE_KEY]: normalized });
    }
  } catch {}
  return normalized;
}

function updateCaptureBadge(enabled) {
  try {
    const actionApi = typeof chrome !== "undefined" ? chrome?.action : null;
    if (!actionApi?.setBadgeText) return;
    if (enabled) {
      actionApi.setBadgeText({ text: "" });
    } else {
      actionApi.setBadgeBackgroundColor?.({ color: "#dc2626" });
      actionApi.setBadgeText({ text: "OFF" });
    }
  } catch {}
}

function cancelAndEraseBrowserDownload(downloadId) {
  chrome.downloads.cancel(downloadId, () => void chrome.runtime.lastError);
  chrome.downloads.erase({ id: downloadId }, () => void chrome.runtime.lastError);
}

function resumeBrowserDownload(downloadId, suggest) {
  if (typeof suggest === "function") suggest();
  chrome.downloads.resume(downloadId, () => void chrome.runtime.lastError);
}

function buildOfferDownloadPayload(item, { cookies, proxyOverride, postEntry, userAgent }) {
  const extraHeaders = postEntry?.contentType ? { "Content-Type": postEntry.contentType } : {};
  return {
    type: "offer_download",
    browser_download_id: item.id,
    url: item.url,
    final_url: item.finalUrl || null,
    filename: item.filename || null,
    mime: item.mime || null,
    file_size: item.fileSize > 0 ? item.fileSize : null,
    referer: item.referrer || null,
    cookies: cookies || null,
    user_agent: userAgent || null,
    headers: extraHeaders,
    method: postEntry ? postEntry.method : null,
    post_body_b64: postEntry ? postEntry.postBodyB64 : null,
    proxy_override: proxyOverride || null,
  };
}

async function openBulkPickerForTab(tab, scope, frameId, bulkSessions) {
  const opts = typeof frameId === "number" ? { frameId } : undefined;
  try {
    const res = await chrome.tabs.sendMessage(tab.id, { kind: "collect_page_links", scope }, opts);
    const sessionId = `${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
    bulkSessions.set(sessionId, {
      links: res?.links || [],
      pageUrl: res?.pageUrl || tab.url || "",
      pageTitle: res?.pageTitle || tab.title || "",
    });
    chrome.tabs.create({
      url: chrome.runtime.getURL(`bulk_picker.html?session=${encodeURIComponent(sessionId)}`),
    });
  } catch {}
}

async function enrichMediaEntryWithTab(tabId, entry) {
  if (entry.pageTitle && entry.pageUrl) return;
  try {
    const tab = await chrome.tabs.get(tabId);
    if (tab) {
      if (!entry.pageTitle && tab.title) entry.pageTitle = tab.title;
      if (!entry.pageUrl && tab.url) entry.pageUrl = tab.url;
    }
  } catch {}
}

function broadcastConfigToAllTabs(payload) {
  try {
    chrome.tabs.query({}, (tabs) => {
      for (const tab of tabs || []) {
        if (tab.id != null) {
          chrome.tabs.sendMessage(tab.id, payload).catch(() => {});
        }
      }
    });
  } catch {}
}

async function submitBulkLinksRequest(msg, requestFn) {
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
  const res = await requestFn(batchMsg, 8000);
  return { ok: res.type === "batch_download_result", acceptedCount: res.accepted_count || 0 };
}

async function probeMediaRequest(msg, requestFn) {
  const headers = await buildMediaRequestHeaders(msg.mediaUrl, msg.pageUrl);
  const reply = await requestFn(
    { type: "probe_media", manifest_url: msg.mediaUrl, headers, page_title: msg.pageTitle || null },
    8000
  );
  return reply.type === "media_probe_result"
    ? { ok: true, result: reply.result }
    : { ok: false, error: reply.message || "probe failed" };
}

async function downloadMediaRequest(msg, requestFn) {
  const [headers, proxyOverride] = await Promise.all([
    buildMediaRequestHeaders(msg.mediaUrl, msg.pageUrl),
    AdmProxy.detectProxyOverrideForUrl(msg.mediaUrl),
  ]);
  const payload = AdmMediaFilter.buildDownloadActionPayload(
    { mediaUrl: msg.mediaUrl, mediaKind: msg.mediaKind, pageTitle: msg.pageTitle },
    {
      headers,
      selection: msg.selection || null,
      proxyOverride,
      filename: msg.filename || msg.pageTitle || "",
    }
  );
  const res = await requestFn(payload);
  return { ok: true, res };
}

function mergeTabMediaEntry(tabMediaMap, tabId, entry) {
  if (!tabMediaMap.has(tabId)) tabMediaMap.set(tabId, new Map());
  const map = tabMediaMap.get(tabId);
  const existing = map.get(entry.mediaUrl);
  if (existing) {
    let changed = false;
    if (!existing.pageTitle && entry.pageTitle) existing.pageTitle = entry.pageTitle;
    if (!existing.pageUrl && entry.pageUrl) existing.pageUrl = entry.pageUrl;
    if (!existing.label && entry.label) { existing.label = entry.label; changed = true; }
    if (!existing.isLive && entry.isLive) { existing.isLive = true; changed = true; }
    if (!existing.isDrmHint && entry.isDrmHint) { existing.isDrmHint = true; changed = true; }
    if (existing.sizeBytes == null && entry.sizeBytes != null) { existing.sizeBytes = entry.sizeBytes; changed = true; }
    return { isNew: false, changed, entry: existing };
  }
  map.set(entry.mediaUrl, entry);
  return { isNew: true, changed: true, entry };
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
    CAPTURE_ENABLED_STORAGE_KEY,
    PendingOfferManager,
    sanitizeTitleFilename,
    extractExtension,
    registerAdmContextMenus,
    collectBrowserCookies,
    buildMediaRequestHeaders,
    normalizeCaptureEnabled,
    loadCaptureEnabled,
    saveCaptureEnabled,
    updateCaptureBadge,
    cancelAndEraseBrowserDownload,
    resumeBrowserDownload,
    buildOfferDownloadPayload,
    openBulkPickerForTab,
    enrichMediaEntryWithTab,
    broadcastConfigToAllTabs,
    submitBulkLinksRequest,
    probeMediaRequest,
    downloadMediaRequest,
    mergeTabMediaEntry,
  };
}
