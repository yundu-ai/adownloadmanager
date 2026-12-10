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
      chrome.downloads.cancel(entry.item.id, () => void chrome.runtime.lastError);
      chrome.downloads.erase({ id: entry.item.id }, () => void chrome.runtime.lastError);
    } else {
      entry.suggest();
      chrome.downloads.resume(entry.item.id, () => void chrome.runtime.lastError);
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

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
    PendingOfferManager,
    sanitizeTitleFilename,
    extractExtension,
    registerAdmContextMenus,
    collectBrowserCookies,
    buildMediaRequestHeaders,
    broadcastConfigToAllTabs,
  };
}
