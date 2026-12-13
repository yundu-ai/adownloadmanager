// Targeted 15-minute DownSub browser capture session (persisted in chrome.storage.session, Ticket 05).
;(function (root) {
  const SESSION_STORAGE_KEY = "adm_downsub_targeted_session_v1"
  const DEFAULT_TTL_MS = 15 * 60 * 1000
  const ALLOWED_EXTENSIONS = new Set(["srt", "vtt", "txt"])

  function buildDownSubUrl(pageUrl) {
    return `https://downsub.com/?url=${encodeURIComponent(String(pageUrl || ""))}`
  }

  function sanitizeStem(raw) {
    const cleaned = String(raw || "")
      .trim()
      // oxlint-disable-next-line no-control-regex
      .replace(/[<>:"/\\|?*\x00-\x1f]/g, "_")
      .replace(/\.+$/, "")
      .trim()
    return cleaned || "subtitle"
  }

  function extractExt(nameOrUrl) {
    const clean = String(nameOrUrl || "")
      .split("?")[0]
      .split("#")[0]
    const base = clean.split("/").pop() || clean
    const dot = base.lastIndexOf(".")
    if (dot < 0 || dot === base.length - 1) return ""
    return base.slice(dot + 1).toLowerCase()
  }

  function isDownSubHost(rawUrl) {
    try {
      const host = new URL(rawUrl).hostname.toLowerCase()
      return host === "downsub.com" || host.endsWith(".downsub.com")
    } catch {
      return false
    }
  }

  class DownSubSessionManager {
    constructor(storageArea) {
      this.storage = storageArea || null
      this.memoryFallback = null
    }

    async save(session) {
      this.memoryFallback = session
      if (this.storage?.set) {
        try {
          await this.storage.set({ [SESSION_STORAGE_KEY]: session })
        } catch {}
      }
    }

    async load() {
      if (this.storage?.get) {
        try {
          const data = await this.storage.get(SESSION_STORAGE_KEY)
          if (data && data[SESSION_STORAGE_KEY]) {
            this.memoryFallback = data[SESSION_STORAGE_KEY]
            return this.memoryFallback
          }
        } catch {}
      }
      return this.memoryFallback
    }

    async clear() {
      this.memoryFallback = null
      if (this.storage?.remove) {
        try {
          await this.storage.remove(SESSION_STORAGE_KEY)
        } catch {}
      }
    }

    async createSession(input, nowMs) {
      const now = typeof nowMs === "number" ? nowMs : Date.now()
      const ttl = typeof input?.ttlMs === "number" && input.ttlMs > 0 ? input.ttlMs : DEFAULT_TTL_MS
      const session = {
        tabId: input?.tabId ?? null,
        pageUrl: String(input?.pageUrl || ""),
        pageTitle: String(input?.pageTitle || ""),
        saveDir: input?.saveDir || null,
        createdAt: now,
        expiresAt: now + ttl,
      }
      await this.save(session)
      return session
    }

    async matchDownload(item, nowMs) {
      const now = typeof nowMs === "number" ? nowMs : Date.now()
      const session = await this.load()
      if (!session) return { matched: false }
      if (now >= session.expiresAt) {
        await this.clear()
        return { matched: false }
      }

      const url = item?.finalUrl || item?.url || ""
      const referrer = item?.referrer || ""
      const fromDownSub =
        isDownSubHost(url) ||
        isDownSubHost(referrer) ||
        (session.tabId != null && item?.tabId != null && item.tabId === session.tabId)
      if (!fromDownSub) return { matched: false }

      const ext = extractExt(item?.filename || url)
      if (!ALLOWED_EXTENSIONS.has(ext)) return { matched: false }

      const stem = sanitizeStem(session.pageTitle || "subtitle")
      return {
        matched: true,
        filename: `${stem}.${ext}`,
        saveDir: session.saveDir || null,
        pageUrl: session.pageUrl,
        pageTitle: session.pageTitle,
      }
    }
  }

  const api = {
    SESSION_STORAGE_KEY,
    DEFAULT_TTL_MS,
    buildDownSubUrl,
    DownSubSessionManager,
  }

  root.AdmDownSub = api
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
