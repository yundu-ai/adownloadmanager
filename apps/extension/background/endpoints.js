// Multi-ADM endpoint profile management & credential parsing for Auto (Native Host) and Custom WS modes.
const ADM_ENDPOINTS_STORAGE_KEY = "adm_endpoints_config"

function normalizeWsUrl(raw) {
  if (typeof raw !== "string") return null
  const trimmed = raw.trim()
  if (!trimmed) return null
  try {
    const url = new URL(trimmed)
    if (url.protocol !== "ws:" && url.protocol !== "wss:") return null
    url.search = ""
    url.hash = ""
    return url.toString().replace(/\/+$/, "")
  } catch {
    return null
  }
}

function defaultProfileName(wsUrl) {
  try {
    const u = new URL(wsUrl)
    return `ADM (${u.host})`
  } catch {
    return "Custom ADM"
  }
}

function parseEndpointCredential(raw) {
  if (typeof raw !== "string") return null
  const trimmed = raw.trim()
  if (!trimmed) return null

  if (trimmed.startsWith("{")) {
    try {
      const obj = JSON.parse(trimmed)
      const wsUrl = normalizeWsUrl(obj.wsUrl || obj.ws || obj.url || "")
      const authToken = String(obj.authToken || obj.token || "").trim()
      const name = typeof obj.name === "string" && obj.name.trim() ? obj.name.trim() : null
      if (wsUrl && authToken) return { wsUrl, authToken, name }
    } catch {}
    return null
  }

  try {
    const u = new URL(trimmed)
    if (u.protocol === "adm:") {
      const wsUrl = normalizeWsUrl(u.searchParams.get("ws") || u.searchParams.get("url") || "")
      const authToken = (u.searchParams.get("token") || "").trim()
      const name = (u.searchParams.get("name") || "").trim() || null
      if (wsUrl && authToken) return { wsUrl, authToken, name }
      return null
    }
    if (u.protocol === "ws:" || u.protocol === "wss:") {
      const authToken = (u.searchParams.get("token") || "").trim()
      const name = (u.searchParams.get("name") || "").trim() || null
      const wsUrl = normalizeWsUrl(trimmed)
      if (wsUrl && authToken) return { wsUrl, authToken, name }
      return null
    }
  } catch {}
  return null
}

function createDefaultEndpointsConfig() {
  return { mode: "auto", activeId: null, profiles: [] }
}

function sanitizeEndpointsConfig(raw) {
  const base = createDefaultEndpointsConfig()
  if (!raw || typeof raw !== "object") return base
  const profiles = []
  const seen = new Set()
  if (Array.isArray(raw.profiles)) {
    for (const item of raw.profiles) {
      if (!item || typeof item !== "object") continue
      const id = typeof item.id === "string" && item.id.trim() ? item.id.trim() : null
      const wsUrl = normalizeWsUrl(item.wsUrl)
      const authToken = typeof item.authToken === "string" ? item.authToken.trim() : ""
      if (!id || seen.has(id) || !wsUrl || !authToken) continue
      seen.add(id)
      const name =
        typeof item.name === "string" && item.name.trim() ? item.name.trim().slice(0, 48) : defaultProfileName(wsUrl)
      profiles.push({ id, name, wsUrl, authToken })
    }
  }
  const activeId =
    typeof raw.activeId === "string" && profiles.some((p) => p.id === raw.activeId) ? raw.activeId : null
  const mode = raw.mode === "custom" && activeId ? "custom" : "auto"
  return { mode, activeId: mode === "custom" ? activeId : null, profiles }
}

function getActiveCustomProfile(config) {
  if (!config || config.mode !== "custom" || !config.activeId) return null
  return config.profiles.find((p) => p.id === config.activeId) || null
}

function generateProfileId() {
  return `adm_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 7)}`
}

function upsertEndpointProfile(config, input, { activate = true } = {}) {
  const next = sanitizeEndpointsConfig(config)
  const wsUrl = normalizeWsUrl(input?.wsUrl)
  if (!wsUrl) return { ok: false, error: "Invalid WebSocket URL (must start with ws:// or wss://)" }

  const existing = input?.id ? next.profiles.find((p) => p.id === input.id) : null
  const rawToken = typeof input?.authToken === "string" ? input.authToken.trim() : ""
  const authToken = rawToken || existing?.authToken || ""
  if (!authToken) return { ok: false, error: "Bearer token is required" }

  const id = existing ? existing.id : generateProfileId()
  const name =
    typeof input?.name === "string" && input.name.trim() ? input.name.trim().slice(0, 48) : defaultProfileName(wsUrl)
  const profile = { id, name, wsUrl, authToken }
  if (existing) {
    next.profiles = next.profiles.map((p) => (p.id === id ? profile : p))
  } else {
    next.profiles = [...next.profiles, profile]
  }
  if (activate) {
    next.mode = "custom"
    next.activeId = id
  }
  return { ok: true, config: next, profile }
}

function deleteEndpointProfile(config, id) {
  const next = sanitizeEndpointsConfig(config)
  next.profiles = next.profiles.filter((p) => p.id !== id)
  if (next.activeId === id) {
    next.mode = "auto"
    next.activeId = null
  }
  return next
}

function selectEndpointTarget(config, { mode, activeId }) {
  const next = sanitizeEndpointsConfig(config)
  if (mode === "custom" && activeId && next.profiles.some((p) => p.id === activeId)) {
    next.mode = "custom"
    next.activeId = activeId
  } else {
    next.mode = "auto"
    next.activeId = null
  }
  return next
}

function toPublicEndpointsSnapshot(config) {
  const clean = sanitizeEndpointsConfig(config)
  return {
    mode: clean.mode,
    activeId: clean.activeId,
    profiles: clean.profiles.map((p) => ({
      id: p.id,
      name: p.name,
      wsUrl: p.wsUrl,
      hasToken: Boolean(p.authToken),
    })),
  }
}

async function loadEndpointsConfig(storage) {
  const store =
    storage !== undefined
      ? storage
      : typeof chrome !== "undefined" && chrome.storage?.local
        ? chrome.storage.local
        : null
  if (!store?.get) return createDefaultEndpointsConfig()
  try {
    const data = await store.get(ADM_ENDPOINTS_STORAGE_KEY)
    return sanitizeEndpointsConfig(data?.[ADM_ENDPOINTS_STORAGE_KEY])
  } catch {
    return createDefaultEndpointsConfig()
  }
}

async function saveEndpointsConfig(config, storage) {
  const clean = sanitizeEndpointsConfig(config)
  const store =
    storage !== undefined
      ? storage
      : typeof chrome !== "undefined" && chrome.storage?.local
        ? chrome.storage.local
        : null
  if (store?.set) {
    try {
      await store.set({ [ADM_ENDPOINTS_STORAGE_KEY]: clean })
    } catch {}
  }
  return clean
}

const AdmEndpoints = {
  ADM_ENDPOINTS_STORAGE_KEY,
  normalizeWsUrl,
  parseEndpointCredential,
  createDefaultEndpointsConfig,
  sanitizeEndpointsConfig,
  getActiveCustomProfile,
  upsertEndpointProfile,
  deleteEndpointProfile,
  selectEndpointTarget,
  toPublicEndpointsSnapshot,
  loadEndpointsConfig,
  saveEndpointsConfig,
}

if (typeof globalThis !== "undefined") globalThis.AdmEndpoints = AdmEndpoints
if (typeof module !== "undefined" && module.exports) module.exports = AdmEndpoints
