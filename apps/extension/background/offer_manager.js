// Pending Download Offer tracker & filename helpers for ADM browser extension.

class PendingOfferManager {
  constructor(onTimeout) {
    this.offers = new Map() // offerId -> { item, suggest, timer }
    this.onTimeout = onTimeout
  }

  track(offerId, item, suggest, timeoutMs = 5 * 60 * 1000) {
    const timer = setTimeout(() => {
      if (this.resolve(offerId, false) && typeof this.onTimeout === "function") {
        this.onTimeout(offerId)
      }
    }, timeoutMs)
    this.offers.set(offerId, { item, suggest, timer })
  }

  resolve(offerId, accepted) {
    const entry = this.offers.get(offerId)
    if (!entry) return false
    this.offers.delete(offerId)
    clearTimeout(entry.timer)
    if (accepted) {
      cancelAndEraseBrowserDownload(entry.item.id)
    } else {
      resumeBrowserDownload(entry.item.id, entry.suggest)
    }
    return true
  }

  releaseAllToBrowser() {
    for (const offerId of Array.from(this.offers.keys())) {
      this.resolve(offerId, false)
    }
  }
}

function sanitizeTitleFilename(title) {
  const cleaned = String(title || "")
    // oxlint-disable-next-line no-control-regex
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, "_")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^\.+|\.+$/g, "")
    .slice(0, 160)
  if (!cleaned) return ""
  return /\.(mp4|mkv)$/i.test(cleaned) ? cleaned : `${cleaned}.mp4`
}

function extractExtension(nameOrUrl) {
  const clean = String(nameOrUrl || "")
    .split("?")[0]
    .split("#")[0]
  const last = clean.split(/[\\/]/).pop() || ""
  const dot = last.lastIndexOf(".")
  return dot > 0 ? last.slice(dot + 1).toLowerCase() : ""
}

function registerAdmContextMenus() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "adm-download-link",
      title: chrome.i18n.getMessage("ctx_download_with_adm") || "Download with ADM",
      contexts: ["link", "video", "audio"],
    })
    chrome.contextMenus.create({
      id: "adm-download-selection",
      title: chrome.i18n.getMessage("ctx_download_selection") || "Download selected links with ADM",
      contexts: ["selection"],
    })
    chrome.contextMenus.create({
      id: "adm-download-all-links",
      title: chrome.i18n.getMessage("ctx_download_all_links") || "Download all links on this page with ADM",
      contexts: ["page", "frame", "link", "selection"],
    })
    chrome.contextMenus.create({
      id: "adm-sync-grabber-cookie",
      title: chrome.i18n.getMessage("ctx_sync_grabber_cookie") || "Sync current site cookie to ADM Site Grabber",
      contexts: ["page"],
    })
  })
}

async function collectBrowserCookies(url, cookieStoreId = null, cookiesApi = null) {
  const api = cookiesApi || (typeof chrome !== "undefined" ? chrome?.cookies : null)
  if (!api?.getAll || !url) return null
  try {
    let list
    if (cookieStoreId) {
      try {
        list = await api.getAll({ url, storeId: String(cookieStoreId) })
      } catch {
        list = await api.getAll({ url })
      }
    } else {
      list = await api.getAll({ url })
    }
    if (!list || !list.length) return null
    return list.map((c) => `${c.name}=${c.value}`).join("; ")
  } catch {
    return null
  }
}

async function buildMediaRequestHeaders(mediaUrl, pageUrl) {
  const headers = { "User-Agent": navigator.userAgent }
  if (pageUrl) headers["Referer"] = pageUrl
  const cookies = await collectBrowserCookies(mediaUrl)
  if (cookies) headers["Cookie"] = cookies
  return headers
}

const CAPTURE_ENABLED_STORAGE_KEY = "captureEnabled"

function normalizeCaptureEnabled(value) {
  return value !== false
}

async function loadCaptureEnabled(storageArea) {
  try {
    const area = storageArea || (typeof chrome !== "undefined" ? chrome?.storage?.local : null)
    if (!area?.get) return true
    const res = await area.get({ [CAPTURE_ENABLED_STORAGE_KEY]: true })
    return normalizeCaptureEnabled(res?.[CAPTURE_ENABLED_STORAGE_KEY])
  } catch {
    return true
  }
}

async function saveCaptureEnabled(enabled, storageArea) {
  const normalized = normalizeCaptureEnabled(enabled)
  try {
    const area = storageArea || (typeof chrome !== "undefined" ? chrome?.storage?.local : null)
    if (area?.set) {
      await area.set({ [CAPTURE_ENABLED_STORAGE_KEY]: normalized })
    }
  } catch {}
  return normalized
}

function updateCaptureBadge(enabled) {
  try {
    const actionApi = typeof chrome !== "undefined" ? chrome?.action : null
    if (!actionApi?.setBadgeText) return
    if (enabled) {
      actionApi.setBadgeText({ text: "" })
    } else {
      actionApi.setBadgeBackgroundColor?.({ color: "#dc2626" })
      actionApi.setBadgeText({ text: "OFF" })
    }
  } catch {}
}

function cancelAndEraseBrowserDownload(downloadId) {
  chrome.downloads.cancel(downloadId, () => void chrome.runtime.lastError)
  chrome.downloads.erase({ id: downloadId }, () => void chrome.runtime.lastError)
}

function resumeBrowserDownload(downloadId, suggest) {
  if (typeof suggest === "function") suggest()
  chrome.downloads.resume(downloadId, () => void chrome.runtime.lastError)
}

function buildOfferDownloadPayload(item, { cookies, proxyOverride, postEntry, userAgent }) {
  const extraHeaders = {}
  if (postEntry?.headers && typeof postEntry.headers === "object") {
    Object.assign(extraHeaders, postEntry.headers)
  }
  if (postEntry?.contentType && !Object.keys(extraHeaders).some((k) => k.toLowerCase() === "content-type")) {
    extraHeaders["Content-Type"] = postEntry.contentType
  }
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
  }
}

const BULK_SESSION_TTL_MS = 30 * 60 * 1000
const MAX_BULK_SESSIONS = 20
const MAX_TAB_MEDIA_ENTRIES = 80
const MAX_TRACKED_MEDIA_TABS = 200

function pruneBulkSessions(bulkSessions, now = Date.now()) {
  if (!bulkSessions) return
  for (const [id, sess] of bulkSessions.entries()) {
    if (sess && typeof sess.createdAt === "number" && now - sess.createdAt > BULK_SESSION_TTL_MS) {
      bulkSessions.delete(id)
    }
  }
  while (bulkSessions.size > MAX_BULK_SESSIONS) {
    bulkSessions.delete(bulkSessions.keys().next().value)
  }
}

function openBulkPickerWithLinks({ links = [], pageUrl = "", pageTitle = "" }, bulkSessions) {
  const now = Date.now()
  pruneBulkSessions(bulkSessions, now)
  const sessionId = `${now}_${Math.random().toString(36).slice(2, 8)}`
  bulkSessions.set(sessionId, {
    links: Array.isArray(links) ? links : [],
    pageUrl: pageUrl || "",
    pageTitle: pageTitle || "",
    createdAt: now,
  })
  pruneBulkSessions(bulkSessions, now)
  chrome.tabs.create({
    url: chrome.runtime.getURL(`ui/bulk_picker.html?session=${encodeURIComponent(sessionId)}`),
  })
  return sessionId
}

async function openBulkPickerForTab(tab, scope, frameId, bulkSessions) {
  const opts = typeof frameId === "number" ? { frameId } : undefined
  try {
    const res = await chrome.tabs.sendMessage(tab.id, { kind: "collect_page_links", scope }, opts)
    openBulkPickerWithLinks(
      {
        links: res?.links || [],
        pageUrl: res?.pageUrl || tab.url || "",
        pageTitle: res?.pageTitle || tab.title || "",
      },
      bulkSessions,
    )
  } catch {}
}

function getBulkHelperApi() {
  if (typeof globalThis !== "undefined" && globalThis.AdmBulk) return globalThis.AdmBulk
  if (typeof require === "function") {
    try {
      return require("../content/bulk_capture.js")
    } catch {}
  }
  return null
}

async function probeSingleUrlSize(url, options = {}) {
  const bulkApi = getBulkHelperApi()
  return bulkApi ? bulkApi.probeSingleUrlSize(url, options) : null
}

async function probeBulkSizesRequest(urls, concurrency = 6, options = {}) {
  const bulkApi = getBulkHelperApi()
  if (!bulkApi) return { ok: false, sizes: {} }
  const sizes = await bulkApi.probeUrlsWithConcurrency(urls, (u) => bulkApi.probeSingleUrlSize(u, options), concurrency)
  return { ok: true, sizes }
}

async function getBulkSessionWithQueues(sessionId, bulkSessions, requestFn) {
  pruneBulkSessions(bulkSessions)
  const sess = bulkSessions.get(sessionId)
  if (!sess) return { ok: false }
  let queues = [{ queue_id: "main", name: "Main Queue" }]
  try {
    const qResp = await requestFn({ type: "list_queues" }, 3000)
    if (qResp.type === "queue_list" && Array.isArray(qResp.queues)) queues = qResp.queues
  } catch {}
  return { ok: true, ...sess, queues }
}

async function resolveTabForCookieSync(msg) {
  let tab = { id: msg.tabId, url: msg.url, cookieStoreId: msg.cookieStoreId || null }
  if (typeof msg.tabId === "number" && msg.tabId >= 0) {
    try {
      const fetched = await chrome.tabs.get(msg.tabId)
      if (fetched) tab = fetched
    } catch {}
  }
  return tab
}

function notifyTabCookieSyncToast(tabId, res) {
  if (tabId == null) return
  const okMsg = (chrome.i18n?.getMessage("status_cookie_synced") || "Synced cookie for {host} to Site Grabber").replace(
    "{host}",
    res.host || "",
  )
  chrome.tabs
    .sendMessage(tabId, { kind: "adm_toast", message: res.ok ? okMsg : res.error, isError: !res.ok })
    .catch(() => {})
}

function buildSyncGrabberCookieEnvelope(siteUrl, cookieHeader, projectId = null) {
  const trimmedUrl = String(siteUrl || "").trim()
  const trimmedCookie = String(cookieHeader || "").trim()
  if (!trimmedUrl || !trimmedCookie) return null
  try {
    const parsed = new URL(trimmedUrl)
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null
  } catch {
    return null
  }
  const normalizedPid = projectId != null && String(projectId).trim().length > 0 ? String(projectId).trim() : null
  return {
    type: "sync_grabber_cookie",
    project_id: normalizedPid,
    site_url: trimmedUrl,
    cookie_header: trimmedCookie,
  }
}

async function syncGrabberCookieForTab(tab, requestFn, { projectId = null, mode = "ws", cookiesApi = null } = {}) {
  if (mode === "disconnected") {
    return { ok: false, errorCode: "disconnected", error: "ADM daemon is not connected" }
  }
  const siteUrl = String(tab?.url || "").trim()
  let host = null
  try {
    const parsed = new URL(siteUrl)
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return { ok: false, errorCode: "unsupported", error: "Current page does not support site cookies" }
    }
    host = parsed.hostname.toLowerCase()
  } catch {
    return { ok: false, errorCode: "unsupported", error: "Current page does not support site cookies" }
  }

  const cookieHeader = await collectBrowserCookies(siteUrl, tab?.cookieStoreId || null, cookiesApi)
  if (!cookieHeader) {
    return { ok: false, host, errorCode: "empty", error: `No cookies found for ${host}` }
  }

  const envelope = buildSyncGrabberCookieEnvelope(siteUrl, cookieHeader, projectId)
  if (!envelope) {
    return { ok: false, host, errorCode: "unsupported", error: "Invalid site URL or empty cookies" }
  }

  try {
    const reply = await requestFn(envelope, 5000)
    if (reply?.type === "ack" && reply.ok !== false) {
      return { ok: true, host, message: reply.message || null }
    }
    return {
      ok: false,
      host,
      errorCode: "failed",
      error: reply?.message || "Failed to sync site cookie",
    }
  } catch (err) {
    return { ok: false, host, errorCode: "failed", error: String(err) }
  }
}

async function enrichMediaEntryWithTab(tabId, entry) {
  if (entry.pageTitle && entry.pageUrl) return
  try {
    const tab = await chrome.tabs.get(tabId)
    if (tab) {
      if (!entry.pageTitle && tab.title) entry.pageTitle = tab.title
      if (!entry.pageUrl && tab.url) entry.pageUrl = tab.url
    }
  } catch {}
}

function broadcastConfigToAllTabs(payload) {
  try {
    chrome.tabs.query({}, (tabs) => {
      for (const tab of tabs || []) {
        if (tab.id != null) {
          chrome.tabs.sendMessage(tab.id, payload).catch(() => {})
        }
      }
    })
  } catch {}
}

async function submitBulkLinksRequest(msg, requestFn) {
  const enriched = await Promise.all(
    (msg.links || []).map(async (link) => ({
      ...link,
      cookies: link?.url ? await collectBrowserCookies(link.url) : null,
    })),
  )
  const batchMsg = AdmBulk.buildBatchSubmitMessage(enriched, {
    queueId: msg.queueId,
    referer: msg.pageUrl,
    cookies: null,
    userAgent: navigator.userAgent,
  })
  const res = await requestFn(batchMsg, 8000)
  return { ok: res.type === "batch_download_result", acceptedCount: res.accepted_count || 0 }
}

async function probeMediaRequest(msg, requestFn) {
  const headers = await buildMediaRequestHeaders(msg.mediaUrl, msg.pageUrl)
  const reply = await requestFn(
    { type: "probe_media", manifest_url: msg.mediaUrl, headers, page_title: msg.pageTitle || null },
    8000,
  )
  return reply.type === "media_probe_result"
    ? { ok: true, result: reply.result }
    : { ok: false, error: reply.message || "probe failed" }
}

async function downloadMediaRequest(msg, requestFn) {
  const explicitNoAudio =
    msg.selection && Object.prototype.hasOwnProperty.call(msg.selection, "audio_url") && msg.selection.audio_url === ""
  const effectiveAudioUrl = explicitNoAudio ? null : msg.selection?.audio_url || msg.pairedAudioUrl || null
  const [headers, proxyOverride, audioHeaders] = await Promise.all([
    buildMediaRequestHeaders(msg.mediaUrl, msg.pageUrl),
    AdmProxy.detectProxyOverrideForUrl(msg.mediaUrl),
    effectiveAudioUrl ? buildMediaRequestHeaders(effectiveAudioUrl, msg.pageUrl) : Promise.resolve({}),
  ])
  const entry = {
    mediaUrl: msg.mediaUrl,
    mediaKind: msg.mediaKind,
    pageTitle: msg.pageTitle,
    pairedAudioUrl: effectiveAudioUrl,
    sizeBytes: msg.sizeBytes ?? null,
    mime: msg.mime || null,
    enrichedFilename: msg.enrichedFilename || null,
    enrichedCategory: msg.enrichedCategory || msg.category || null,
    enrichedSubdirectory: msg.enrichedSubdirectory || msg.subdirectory || null,
    enrichedMetadata: msg.enrichedMetadata || msg.metadata || null,
  }
  const opts = {
    headers,
    audioHeaders,
    pairedAudioUrl: effectiveAudioUrl,
    pageUrl: msg.pageUrl || null,
    selection: msg.selection || null,
    subtitleAttachments: msg.subtitleAttachments || null,
    proxyOverride,
    filename: msg.enrichedFilename || msg.filename || msg.pageTitle || "",
    category: entry.enrichedCategory,
    subdirectory: entry.enrichedSubdirectory,
    pluginMetadata: entry.enrichedMetadata,
  }
  const useOffer = !msg.isLive && msg.confirmOffer !== false
  const payload = useOffer
    ? AdmMediaFilter.buildMediaOfferPayload(entry, opts)
    : AdmMediaFilter.buildDownloadActionPayload(entry, opts)
  const res = await requestFn(payload, useOffer ? 10000 : 5000)
  if (res?.type === "error") {
    return { ok: false, error: res.message || res.code || "ADM error", res }
  }
  return {
    ok: true,
    pendingConfirmation: Boolean(res?.pending_confirmation),
    accepted: Boolean(res?.accepted),
    offerId: res?.offer_id || null,
    taskId: res?.task_id || null,
    reason: res?.reason || null,
    res,
  }
}

function mergeTabMediaEntry(tabMediaMap, tabId, entry) {
  if (!tabMediaMap.has(tabId)) {
    tabMediaMap.set(tabId, new Map())
    while (tabMediaMap.size > MAX_TRACKED_MEDIA_TABS) {
      tabMediaMap.delete(tabMediaMap.keys().next().value)
    }
  }
  const map = tabMediaMap.get(tabId)
  const existing = map.get(entry.mediaUrl)
  if (existing) {
    let changed = false
    if (!existing.pageTitle && entry.pageTitle) existing.pageTitle = entry.pageTitle
    if (!existing.pageUrl && entry.pageUrl) existing.pageUrl = entry.pageUrl
    if (!existing.label && entry.label) {
      existing.label = entry.label
      changed = true
    }
    if (typeof entry.isLive === "boolean" && (entry.isLiveReliable || !existing.isLiveReliable)) {
      if (existing.isLive !== entry.isLive) {
        existing.isLive = entry.isLive
        changed = true
      }
      if (entry.isLiveReliable && !existing.isLiveReliable) {
        existing.isLiveReliable = true
        changed = true
      }
    }
    if (!existing.isDrmHint && entry.isDrmHint) {
      existing.isDrmHint = true
      changed = true
    }
    if (entry.sizeBytes != null && (existing.sizeBytes == null || entry.sizeBytes > existing.sizeBytes)) {
      existing.sizeBytes = entry.sizeBytes
      changed = true
    }
    if (entry.detectedAt) existing.detectedAt = entry.detectedAt
    if (entry.trackMeta && !existing.trackMeta) existing.trackMeta = entry.trackMeta
    if (entry.trackRole && !existing.trackRole) existing.trackRole = entry.trackRole
    if (entry.boundBlobUrl && existing.boundBlobUrl !== entry.boundBlobUrl) {
      existing.boundBlobUrl = entry.boundBlobUrl
      changed = true
    }
    if (entry.enrichedFilename && !existing.enrichedFilename) {
      existing.enrichedFilename = entry.enrichedFilename
      changed = true
    }
    if (entry.enrichedTitle && !existing.enrichedTitle) {
      existing.enrichedTitle = entry.enrichedTitle
      changed = true
    }
    return { isNew: false, changed, entry: existing }
  }
  map.set(entry.mediaUrl, entry)
  while (map.size > MAX_TAB_MEDIA_ENTRIES) {
    map.delete(map.keys().next().value)
  }
  return { isNew: true, changed: true, entry }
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
    openBulkPickerWithLinks,
    openBulkPickerForTab,
    pruneBulkSessions,
    MAX_TAB_MEDIA_ENTRIES,
    MAX_BULK_SESSIONS,
    probeSingleUrlSize,
    probeBulkSizesRequest,
    getBulkSessionWithQueues,
    resolveTabForCookieSync,
    notifyTabCookieSyncToast,
    buildSyncGrabberCookieEnvelope,
    syncGrabberCookieForTab,
    enrichMediaEntryWithTab,
    broadcastConfigToAllTabs,
    submitBulkLinksRequest,
    probeMediaRequest,
    downloadMediaRequest,
    mergeTabMediaEntry,
  }
}
