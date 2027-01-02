// Dual-channel IPC transport for ADM browser extensions (WebSocket primary + Native Messaging fallback).
const IPC_SESSION_AUTH_KEY = "adm_ipc_session_auth"

class AdmIpcTransport {
  constructor({
    defaultWsUrl,
    nativeHost,
    onEnvelope,
    onConnected,
    onDisconnect,
    sessionStorage,
    WebSocketImpl,
    connectNativeImpl,
    reconnectDelayMs = 5000,
  }) {
    this.defaultWsUrl = defaultWsUrl
    this.wsUrl = defaultWsUrl
    this.nativeHost = nativeHost
    this.onEnvelope = onEnvelope
    this.onConnected = onConnected
    this.onDisconnect = onDisconnect
    this.sessionStorage =
      sessionStorage !== undefined
        ? sessionStorage
        : typeof chrome !== "undefined" && chrome.storage?.session
          ? chrome.storage.session
          : null
    this.WebSocketImpl = WebSocketImpl || (typeof WebSocket !== "undefined" ? WebSocket : null)
    this.connectNativeImpl =
      connectNativeImpl ||
      (typeof chrome !== "undefined" && chrome.runtime?.connectNative
        ? (host) => chrome.runtime.connectNative(host)
        : null)
    this.reconnectDelayMs = reconnectDelayMs
    this.mode = "disconnected"
    this.ws = null
    this.port = null
    this.seq = 1
    this.pending = new Map()
    this.authToken = null
    this.endpointMode = "auto"
    this.customTarget = null
    this.lastError = null
    this.lastNativeError = null
    this.keepaliveTimer = null
    this.reconnectTimer = null
    this.connectEpoch = 0
  }

  setEndpointTarget(target) {
    if (target && typeof target.wsUrl === "string" && target.wsUrl.trim() && typeof target.authToken === "string" && target.authToken.trim()) {
      this.endpointMode = "custom"
      this.customTarget = {
        id: target.id || null,
        name: target.name || target.wsUrl.trim(),
        wsUrl: target.wsUrl.trim(),
        authToken: target.authToken.trim(),
      }
      this.wsUrl = this.customTarget.wsUrl
      this.authToken = this.customTarget.authToken
    } else {
      this.endpointMode = "auto"
      this.customTarget = null
      this.wsUrl = this.defaultWsUrl
      this.authToken = null
    }
    this.lastError = null
    this.lastNativeError = null
  }

  async restoreSessionAuth() {
    if (this.authToken || !this.sessionStorage?.get) return
    try {
      const data = await this.sessionStorage.get(IPC_SESSION_AUTH_KEY)
      const saved = data?.[IPC_SESSION_AUTH_KEY]
      if (saved && typeof saved.authToken === "string" && saved.authToken.trim()) {
        this.authToken = saved.authToken.trim()
        if (typeof saved.wsUrl === "string" && saved.wsUrl.trim()) {
          this.wsUrl = saved.wsUrl.trim()
        }
      }
    } catch {}
  }

  setAuthConfig(authToken, wsUrl) {
    if (this.endpointMode === "custom") return
    if (typeof authToken === "string" && authToken.trim()) {
      this.authToken = authToken.trim()
    }
    if (typeof wsUrl === "string" && wsUrl.trim()) {
      this.wsUrl = wsUrl.trim()
    }
    if (this.authToken && this.sessionStorage?.set) {
      try {
        Promise.resolve(
          this.sessionStorage.set({
            [IPC_SESSION_AUTH_KEY]: { authToken: this.authToken, wsUrl: this.wsUrl },
          }),
        ).catch(() => {})
      } catch {}
    }
  }

  clearCachedAuth() {
    this.authToken = null
    if (this.sessionStorage?.remove) {
      try {
        Promise.resolve(this.sessionStorage.remove(IPC_SESSION_AUTH_KEY)).catch(() => {})
      } catch {}
    }
  }

  async connect() {
    const epoch = ++this.connectEpoch
    this.disconnect({ keepEpoch: true })

    if (this.endpointMode === "custom" && this.customTarget) {
      this.wsUrl = this.customTarget.wsUrl
      this.authToken = this.customTarget.authToken
      const wsOk = await this.tryWebSocket(2000, epoch)
      if (epoch !== this.connectEpoch) return
      if (!wsOk) {
        this.mode = "disconnected"
        this.lastError = `WebSocket connection failed (${this.wsUrl})`
        this.scheduleReconnect()
      }
      return
    }

    await this.restoreSessionAuth()
    if (epoch !== this.connectEpoch) return

    // `adm-daemon` enforces bearer token auth on WebSocket handshakes; bootstrap via Native Messaging first when no token is cached.
    if (this.authToken) {
      const wsOk = await this.tryWebSocket(1500, epoch)
      if (epoch !== this.connectEpoch) return
      if (wsOk) return
      this.clearCachedAuth()
    }
    this.connectNativeFallback(epoch)
  }

  async upgradeToWebSocket(timeoutMs = 1500) {
    if (this.mode !== "native" || !this.authToken || !this.WebSocketImpl) return false
    const epoch = this.connectEpoch
    const candidate = await this.openAuthenticatedWebSocket(timeoutMs)
    const wsOpenState = this.WebSocketImpl?.OPEN ?? 1
    if (!candidate || candidate.readyState !== wsOpenState) return false
    if (epoch !== this.connectEpoch || this.mode !== "native") {
      try {
        candidate.close()
      } catch {}
      return false
    }

    const oldPort = this.port
    this.port = null
    this.attachActiveWebSocket(candidate)
    if (oldPort) {
      try {
        oldPort.disconnect()
      } catch {}
    }
    return true
  }

  openAuthenticatedWebSocket(timeoutMs) {
    return new Promise((resolve) => {
      if (!this.WebSocketImpl || !this.authToken) {
        return resolve(null)
      }
      const base = (this.wsUrl || this.defaultWsUrl).replace(/\/+$/, "")
      const url = `${base}/?token=${encodeURIComponent(this.authToken)}`
      let settled = false
      function done(wsOrNull) {
        if (settled) return
        settled = true
        clearTimeout(timer)
        resolve(wsOrNull)
      }

      let ws
      try {
        ws = new this.WebSocketImpl(url, "adm.v1")
      } catch {
        return done(null)
      }

      const timer = setTimeout(() => {
        try {
          ws.close()
        } catch {}
        done(null)
      }, timeoutMs)

      ws.onopen = () => done(ws)
      ws.onerror = () => done(null)
      ws.onclose = () => done(null)
    })
  }

  attachActiveWebSocket(ws) {
    this.ws = ws
    this.mode = "ws"
    this.lastError = null
    this.lastNativeError = null
    ws.onmessage = (ev) => {
      try {
        this.dispatchIncoming(JSON.parse(ev.data))
      } catch {}
    }
    ws.onerror = () => {}
    ws.onclose = () => {
      if (this.ws === ws) {
        this.ws = null
        this.mode = "disconnected"
        this.rejectAllPending("ws closed")
        this.onDisconnect?.()
        this.scheduleReconnect()
      }
    }
    this.startKeepalive()
  }

  async tryWebSocket(timeoutMs, epoch = this.connectEpoch) {
    const ws = await this.openAuthenticatedWebSocket(timeoutMs)
    if (!ws) return false
    if (epoch !== this.connectEpoch) {
      try {
        ws.close()
      } catch {}
      return false
    }
    this.attachActiveWebSocket(ws)
    this.onConnected?.()
    return true
  }

  connectNativeFallback(epoch = this.connectEpoch) {
    if (epoch !== this.connectEpoch) return
    if (!this.connectNativeImpl) {
      this.mode = "disconnected"
      this.scheduleReconnect()
      return
    }
    try {
      const port = this.connectNativeImpl(this.nativeHost)
      this.port = port
      this.mode = "native"
      port.onMessage.addListener((env) => this.dispatchIncoming(env))
      port.onDisconnect.addListener(() => {
        const rawErr = typeof chrome !== "undefined" ? chrome?.runtime?.lastError : null
        const lastError = rawErr ? rawErr.message || String(rawErr) : null
        if (this.port === port) {
          this.port = null
          this.mode = "disconnected"
          this.lastNativeError = lastError
          this.lastError = lastError
          this.rejectAllPending(lastError || "native host disconnected")
          this.onDisconnect?.()
          this.scheduleReconnect()
        }
      })
      this.startKeepalive()
      this.onConnected?.()
    } catch {
      this.mode = "disconnected"
      this.scheduleReconnect()
    }
  }

  startKeepalive() {
    if (this.keepaliveTimer) clearInterval(this.keepaliveTimer)
    this.keepaliveTimer = setInterval(() => {
      if (this.mode !== "disconnected") {
        this.request({ type: "ping" }, 4000).catch(() => {})
      }
    }, 15000)
  }

  disconnect({ keepEpoch = false } = {}) {
    if (!keepEpoch) {
      this.connectEpoch++
    }
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer)
      this.reconnectTimer = null
    }
    if (this.keepaliveTimer) {
      clearInterval(this.keepaliveTimer)
      this.keepaliveTimer = null
    }
    if (this.ws) {
      const oldWs = this.ws
      this.ws = null
      try {
        oldWs.close()
      } catch {}
    }
    if (this.port) {
      const oldPort = this.port
      this.port = null
      try {
        oldPort.disconnect()
      } catch {}
    }
    this.mode = "disconnected"
  }

  scheduleReconnect() {
    if (this.reconnectTimer) clearTimeout(this.reconnectTimer)
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null
      if (this.mode === "disconnected") this.connect()
    }, this.reconnectDelayMs)
  }

  request(body, timeoutMs = 5000) {
    return new Promise((resolve, reject) => {
      if (this.mode === "disconnected") {
        return reject(new Error("ADM daemon disconnected"))
      }
      const seq = this.seq++
      const env = { seq, ...body }
      const timer = setTimeout(() => {
        this.pending.delete(seq)
        reject(new Error(`IPC timeout for seq ${seq}`))
      }, timeoutMs)
      this.pending.set(seq, { resolve, reject, timer })

      try {
        const wsOpenState = this.WebSocketImpl?.OPEN ?? 1
        if (this.mode === "ws" && this.ws?.readyState === wsOpenState) {
          this.ws.send(JSON.stringify(env))
        } else if (this.mode === "native" && this.port) {
          this.port.postMessage(env)
        } else {
          throw new Error("transport not ready")
        }
      } catch (err) {
        clearTimeout(timer)
        this.pending.delete(seq)
        reject(err)
      }
    })
  }

  dispatchIncoming(env) {
    if (!env) return
    if (env.reply_to != null && this.pending.has(env.reply_to)) {
      const p = this.pending.get(env.reply_to)
      this.pending.delete(env.reply_to)
      clearTimeout(p.timer)
      p.resolve(env)
      return
    }
    this.onEnvelope?.(env)
  }

  rejectAllPending(reason) {
    for (const [, p] of this.pending) {
      clearTimeout(p.timer)
      p.reject(new Error(reason))
    }
    this.pending.clear()
  }
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = { AdmIpcTransport, IPC_SESSION_AUTH_KEY }
}
