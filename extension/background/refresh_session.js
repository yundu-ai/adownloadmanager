// Persistent, host-verified Address Refresh session store for MV3 Service Workers (Ticket 12).
(function (root) {
  const REFRESH_SESSION_STORAGE_KEY = "adm_active_refresh_session";
  const DEFAULT_REFRESH_TTL_MS = 5 * 60 * 1000;
  const REFRESHABLE_MEDIA_KINDS = new Set(["hls", "dash", "mp4", "webm"]);

  const MULTI_PART_PUBLIC_SUFFIXES = new Set([
    "co.uk", "org.uk", "ac.uk", "gov.uk", "me.uk",
    "com.cn", "net.cn", "org.cn", "gov.cn", "edu.cn",
    "com.au", "net.au", "org.au", "edu.au",
    "co.jp", "ne.jp", "or.jp", "ac.jp", "go.jp",
    "com.br", "com.tw", "com.hk", "com.sg", "com.mx", "com.tr", "com.ar",
    "co.kr", "co.in", "co.nz", "co.za", "co.id",
  ]);

  function isIpAddress(host) {
    if (!host) return false;
    if (/^\d{1,3}(\.\d{1,3}){3}$/.test(host)) return true;
    return host.includes(":");
  }

  function extractHost(urlOrHost) {
    const raw = String(urlOrHost || "").trim();
    if (!raw) return null;
    if (/^[a-z][a-z0-9+.-]*:\/\//i.test(raw)) {
      try {
        const parsed = new URL(raw);
        if (!/^https?:$|^ftps?:$/i.test(parsed.protocol)) return null;
        return parsed.hostname.toLowerCase().replace(/\.$/, "") || null;
      } catch {
        return null;
      }
    }
    if (!raw.includes("/") && !/\s/.test(raw)) {
      const cleaned = raw.replace(/:\d+$/, "").toLowerCase().replace(/\.$/, "");
      if (/^[a-z0-9.-]+$/.test(cleaned) || cleaned.startsWith("[")) {
        return cleaned.replace(/^\[|\]$/g, "") || null;
      }
    }
    return null;
  }

  function extractRegistrableDomain(host) {
    const h = extractHost(host);
    if (!h) return null;
    if (isIpAddress(h) || !h.includes(".")) return h;
    const parts = h.split(".").filter(Boolean);
    if (parts.length <= 2) return parts.join(".");
    const lastTwo = parts.slice(-2).join(".");
    if (MULTI_PART_PUBLIC_SUFFIXES.has(lastTwo) && parts.length >= 3) {
      return parts.slice(-3).join(".");
    }
    return lastTwo;
  }

  function hostsShareSite(hostA, hostB) {
    const a = extractHost(hostA);
    const b = extractHost(hostB);
    if (!a || !b) return false;
    if (a === b) return true;
    if (isIpAddress(a) || isIpAddress(b)) return false;
    if (a.endsWith("." + b) || b.endsWith("." + a)) return true;
    const regA = extractRegistrableDomain(a);
    const regB = extractRegistrableDomain(b);
    return Boolean(regA && regB && regA.includes(".") && regA === regB);
  }

  function matchesRefreshCapture(session, captureUrl, tabUrl = null, mediaKind = null, now = Date.now()) {
    if (!session || !session.taskId) return false;
    if (typeof session.expiresAt === "number" && now >= session.expiresAt) return false;

    const kind = String(session.taskKind || "file").toLowerCase();
    const mk = mediaKind ? String(mediaKind).toLowerCase() : null;

    if (kind === "media") {
      if (!mk || !REFRESHABLE_MEDIA_KINDS.has(mk)) return false;
    } else if (mk && mk !== "file") {
      return false;
    }

    if (session.expectedHost) {
      const captureHost = extractHost(captureUrl);
      const sourceHost = extractHost(tabUrl);
      if (
        !hostsShareSite(captureHost, session.expectedHost) &&
        !hostsShareSite(sourceHost, session.expectedHost)
      ) {
        return false;
      }
    }

    return true;
  }

  function buildRefreshCompletionPayload(
    session,
    {
      newUrl,
      referer = null,
      cookies = null,
      userAgent = null,
      postEntry = null,
      extraHeaders = null,
    } = {}
  ) {
    const headers = {};
    if (postEntry?.headers && typeof postEntry.headers === "object") {
      Object.assign(headers, postEntry.headers);
    }
    if (
      postEntry?.contentType &&
      !Object.keys(headers).some((k) => k.toLowerCase() === "content-type")
    ) {
      headers["Content-Type"] = postEntry.contentType;
    }
    if (extraHeaders && typeof extraHeaders === "object") {
      Object.assign(headers, extraHeaders);
    }

    const payload = {
      type: "complete_address_refresh",
      task_id: session.taskId,
      new_url: newUrl,
      referer: referer || null,
      cookies: cookies || null,
      user_agent: userAgent || null,
      headers,
    };
    if (postEntry?.method) payload.method = postEntry.method;
    if (postEntry?.postBodyB64) payload.post_body_b64 = postEntry.postBodyB64;
    return payload;
  }

  async function tryCompleteFileRefresh(
    refreshStore,
    activeRefresh,
    item,
    { url, cookies, postEntry, userAgent, requestFn }
  ) {
    if (!activeRefresh) return false;
    const payload = buildRefreshCompletionPayload(activeRefresh, {
      newUrl: url,
      referer: item.referrer || null,
      cookies,
      userAgent,
      postEntry,
    });
    const decision = await requestFn(payload, 5000);
    if (decision?.type === "download_decision" && decision.accepted) {
      await refreshStore.clear(activeRefresh.taskId);
      return true;
    }
    return false;
  }

  async function tryCompleteMediaRefresh(
    refreshStore,
    entry,
    { userAgent, requestFn, collectCookiesFn }
  ) {
    const activeRefresh = await refreshStore.getActive();
    if (!matchesRefreshCapture(activeRefresh, entry.mediaUrl, entry.pageUrl || null, entry.mediaKind)) {
      return false;
    }
    const cookies = typeof collectCookiesFn === "function" ? await collectCookiesFn(entry.mediaUrl) : null;
    await refreshStore.clear(activeRefresh.taskId);
    const payload = buildRefreshCompletionPayload(activeRefresh, {
      newUrl: entry.mediaUrl,
      referer: entry.pageUrl || null,
      cookies,
      userAgent,
    });
    requestFn(payload).catch(() => {});
    return true;
  }

  class AddressRefreshSessionStore {
    constructor({
      storageArea,
      fallbackStorageArea,
      ttlMs = DEFAULT_REFRESH_TTL_MS,
      nowFn = () => Date.now(),
      onExpire = null,
    } = {}) {
      const hasExplicitPrimary = storageArea !== undefined;
      const hasExplicitFallback = fallbackStorageArea !== undefined;
      this.primaryStorage = hasExplicitPrimary
        ? storageArea
        : typeof chrome !== "undefined"
        ? chrome?.storage?.session || null
        : null;
      this.fallbackStorage = hasExplicitFallback
        ? fallbackStorageArea
        : typeof chrome !== "undefined"
        ? chrome?.storage?.local || null
        : null;
      this.ttlMs = Math.max(1000, Number(ttlMs) || DEFAULT_REFRESH_TTL_MS);
      this.nowFn = nowFn;
      this.onExpire = onExpire;
      this.current = null;
      this.timer = null;
      this.isHydrated = false;
      this._hydratePromise = null;
    }

    _resolveStorages() {
      const list = [];
      if (this.primaryStorage?.get && this.primaryStorage?.set) list.push(this.primaryStorage);
      if (
        this.fallbackStorage?.get &&
        this.fallbackStorage?.set &&
        this.fallbackStorage !== this.primaryStorage
      ) {
        list.push(this.fallbackStorage);
      }
      return list;
    }

    async _readPersisted() {
      for (const area of this._resolveStorages()) {
        try {
          const res = await area.get(REFRESH_SESSION_STORAGE_KEY);
          const stored = res?.[REFRESH_SESSION_STORAGE_KEY];
          if (stored && typeof stored === "object" && stored.taskId) {
            return stored;
          }
        } catch {}
      }
      return null;
    }

    async _writePersisted(session) {
      for (const area of this._resolveStorages()) {
        try {
          await area.set({ [REFRESH_SESSION_STORAGE_KEY]: session });
          return true;
        } catch {}
      }
      return false;
    }

    async _removePersisted() {
      for (const area of this._resolveStorages()) {
        try {
          if (typeof area.remove === "function") {
            await area.remove(REFRESH_SESSION_STORAGE_KEY);
          } else if (typeof area.set === "function") {
            await area.set({ [REFRESH_SESSION_STORAGE_KEY]: null });
          }
        } catch {}
      }
    }

    _scheduleExpiry(session) {
      if (this.timer) {
        clearTimeout(this.timer);
        this.timer = null;
      }
      if (!session || typeof session.expiresAt !== "number") return;
      const delay = Math.max(0, session.expiresAt - this.nowFn());
      this.timer = setTimeout(() => {
        const expiredId = session.taskId;
        this.clear(expiredId).then(() => {
          if (typeof this.onExpire === "function") this.onExpire(expiredId);
        });
      }, delay);
      if (typeof this.timer?.unref === "function") this.timer.unref();
    }

    async hydrate() {
      if (this.isHydrated) return this.current;
      if (!this._hydratePromise) {
        this._hydratePromise = (async () => {
          const persisted = await this._readPersisted();
          this.isHydrated = true;
          // Preserve a session already started in memory while hydrate was in flight.
          if (this.current) return this.current;
          if (!persisted) return null;
          if (typeof persisted.expiresAt === "number" && this.nowFn() >= persisted.expiresAt) {
            await this._removePersisted();
            return null;
          }
          this.current = persisted;
          this._scheduleExpiry(persisted);
          return persisted;
        })();
      }
      return this._hydratePromise;
    }

    async start(env, fallbackTaskUrl = null) {
      if (!env || !env.task_id) return null;
      const referer = env.referer || null;
      const expectedHost =
        extractHost(referer) ||
        extractHost(env.expected_host) ||
        extractHost(env.original_url) ||
        extractHost(env.url) ||
        extractHost(fallbackTaskUrl) ||
        null;

      const session = {
        taskId: String(env.task_id),
        taskKind: String(env.task_kind || "file"),
        referer,
        expectedHost,
        filename: String(env.filename || ""),
        expiresAt: this.nowFn() + this.ttlMs,
      };

      this.current = session;
      this.isHydrated = true;
      this._scheduleExpiry(session);
      await this._writePersisted(session);
      return session;
    }

    async getActive() {
      if (!this.isHydrated) {
        await this.hydrate();
      }
      if (!this.current) return null;
      if (typeof this.current.expiresAt === "number" && this.nowFn() >= this.current.expiresAt) {
        await this.clear(this.current.taskId);
        return null;
      }
      return this.current;
    }

    async clear(taskId = null) {
      if (taskId && this.current && this.current.taskId !== taskId) {
        return false;
      }
      if (this.timer) {
        clearTimeout(this.timer);
        this.timer = null;
      }
      this.current = null;
      this.isHydrated = true;
      await this._removePersisted();
      return true;
    }
  }

  const api = {
    REFRESH_SESSION_STORAGE_KEY,
    DEFAULT_REFRESH_TTL_MS,
    REFRESHABLE_MEDIA_KINDS,
    extractHost,
    extractRegistrableDomain,
    hostsShareSite,
    matchesRefreshCapture,
    buildRefreshCompletionPayload,
    tryCompleteFileRefresh,
    tryCompleteMediaRefresh,
    AddressRefreshSessionStore,
  };

  root.AdmRefreshSession = api;
  root.AddressRefreshSessionStore = AddressRefreshSessionStore;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : self);
