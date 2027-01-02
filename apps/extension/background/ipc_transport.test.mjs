import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { describe, it } from "node:test"

const require = createRequire(import.meta.url)
const { AdmIpcTransport, IPC_SESSION_AUTH_KEY } = require("./ipc_transport.js")

function createMemorySessionStorage(initial = {}) {
  const backing = { ...initial }
  return {
    backing,
    async get(key) {
      return { [key]: backing[key] }
    },
    async set(obj) {
      Object.assign(backing, obj)
    },
    async remove(key) {
      delete backing[key]
    },
  }
}

function createFakePort() {
  const msgListeners = []
  const discListeners = []
  const posted = []
  let disconnected = false
  return {
    posted,
    get disconnected() {
      return disconnected
    },
    onMessage: { addListener: (fn) => msgListeners.push(fn) },
    onDisconnect: { addListener: (fn) => discListeners.push(fn) },
    postMessage: (env) => posted.push(env),
    disconnect: () => {
      disconnected = true
      for (const fn of discListeners) fn()
    },
    emitMessage: (env) => {
      for (const fn of msgListeners) fn(env)
    },
    emitDisconnect: () => {
      disconnected = true
      for (const fn of discListeners) fn()
    },
  }
}

function createFakeWebSocketClass({ shouldSucceed = true } = {}) {
  const instances = []
  class FakeWebSocket {
    static OPEN = 1
    static CLOSED = 3
    constructor(url, proto) {
      this.url = url
      this.proto = proto
      this.readyState = 0
      this.sent = []
      instances.push(this)
      queueMicrotask(() => {
        if (shouldSucceed) {
          this.readyState = FakeWebSocket.OPEN
          this.onopen?.()
        } else {
          this.readyState = FakeWebSocket.CLOSED
          this.onerror?.(new Error("ws refused"))
          this.onclose?.()
        }
      })
    }
    send(data) {
      this.sent.push(JSON.parse(data))
    }
    close() {
      this.readyState = FakeWebSocket.CLOSED
      this.onclose?.()
    }
  }
  return { FakeWebSocket, instances }
}

describe("ADM Extension Dual-Channel IPC Transport", () => {
  it("bootstraps via Native Messaging when no auth token is cached and upgrades smoothly to WebSocket", async () => {
    const storage = createMemorySessionStorage()
    const { FakeWebSocket, instances } = createFakeWebSocketClass({ shouldSucceed: true })
    let nativePort = null
    let connectedCount = 0
    let disconnectCount = 0

    const transport = new AdmIpcTransport({
      defaultWsUrl: "ws://127.0.0.1:17890",
      nativeHost: "com.adm.downloader",
      sessionStorage: storage,
      WebSocketImpl: FakeWebSocket,
      connectNativeImpl: () => {
        nativePort = createFakePort()
        return nativePort
      },
      onConnected: () => connectedCount++,
      onDisconnect: () => disconnectCount++,
    })

    await transport.connect()
    // Without cached auth token, must skip unauthenticated WebSocket attempt and connect via Native Messaging.
    assert.equal(instances.length, 0)
    assert.equal(transport.mode, "native")
    assert.equal(connectedCount, 1)

    // Bootstrap token via Welcome over Native Messaging and persist to session storage.
    transport.setAuthConfig("secret-token-123", "ws://127.0.0.1:17890")
    assert.deepEqual(storage.backing[IPC_SESSION_AUTH_KEY], {
      authToken: "secret-token-123",
      wsUrl: "ws://127.0.0.1:17890",
    })

    // Smoothly upgrade to authenticated WebSocket without firing onDisconnect.
    const upgraded = await transport.upgradeToWebSocket(500)
    assert.equal(upgraded, true)
    assert.equal(transport.mode, "ws")
    assert.equal(instances.length, 1)
    assert.equal(instances[0].url, "ws://127.0.0.1:17890/?token=secret-token-123")
    assert.equal(nativePort.disconnected, true)
    assert.equal(disconnectCount, 0)

    transport.disconnect()
  })

  it("restores cached session token for direct WebSocket connect and falls back to Native when token is stale", async () => {
    const storage = createMemorySessionStorage({
      [IPC_SESSION_AUTH_KEY]: {
        authToken: "stale-token",
        wsUrl: "ws://127.0.0.1:17890",
      },
    })
    const { FakeWebSocket, instances } = createFakeWebSocketClass({ shouldSucceed: false })
    let nativeCalls = 0

    const transport = new AdmIpcTransport({
      defaultWsUrl: "ws://127.0.0.1:17890",
      nativeHost: "com.adm.downloader",
      sessionStorage: storage,
      WebSocketImpl: FakeWebSocket,
      connectNativeImpl: () => {
        nativeCalls++
        return createFakePort()
      },
    })

    await transport.connect()
    // Tried WS with cached token first, failed, cleared stale token, and fell back to Native Messaging.
    assert.equal(instances.length, 1)
    assert.equal(instances[0].url, "ws://127.0.0.1:17890/?token=stale-token")
    assert.equal(transport.authToken, null)
    assert.equal(storage.backing[IPC_SESSION_AUTH_KEY], undefined)
    assert.equal(nativeCalls, 1)
    assert.equal(transport.mode, "native")

    transport.disconnect()
  })

  it("keeps Native Messaging active if WebSocket upgrade fails", async () => {
    const storage = createMemorySessionStorage()
    const { FakeWebSocket } = createFakeWebSocketClass({ shouldSucceed: false })
    let nativePort = null

    const transport = new AdmIpcTransport({
      defaultWsUrl: "ws://127.0.0.1:17890",
      nativeHost: "com.adm.downloader",
      sessionStorage: storage,
      WebSocketImpl: FakeWebSocket,
      connectNativeImpl: () => {
        nativePort = createFakePort()
        return nativePort
      },
    })

    await transport.connect()
    transport.setAuthConfig("tok-abc", "ws://127.0.0.1:17890")
    const upgraded = await transport.upgradeToWebSocket(500)
    assert.equal(upgraded, false)
    assert.equal(transport.mode, "native")
    assert.equal(nativePort.disconnected, false)

    transport.disconnect()
  })

  it("consumes chrome.runtime.lastError on native port disconnect", async () => {
    const storage = createMemorySessionStorage()
    const { FakeWebSocket } = createFakeWebSocketClass({ shouldSucceed: false })
    let nativePort = null
    let lastErrorReadCount = 0
    const prevChrome = globalThis.chrome

    globalThis.chrome = {
      runtime: {
        get lastError() {
          lastErrorReadCount++
          return { message: "Access to the specified native messaging host is forbidden." }
        },
      },
    }

    let transport = null
    try {
      transport = new AdmIpcTransport({
        defaultWsUrl: "ws://127.0.0.1:17890",
        nativeHost: "com.adm.downloader",
        sessionStorage: storage,
        WebSocketImpl: FakeWebSocket,
        connectNativeImpl: () => {
          nativePort = createFakePort()
          return nativePort
        },
      })

      await transport.connect()
      nativePort.disconnect()

      assert.equal(lastErrorReadCount, 1)
      assert.equal(transport.mode, "disconnected")
      assert.equal(
        transport.lastNativeError,
        "Access to the specified native messaging host is forbidden.",
      )
    } finally {
      transport?.disconnect()
      if (prevChrome === undefined) delete globalThis.chrome
      else globalThis.chrome = prevChrome
    }
  })

  it("connects directly to custom WS endpoint without falling back to Native Messaging", async () => {
    const storage = createMemorySessionStorage()
    const { FakeWebSocket, instances } = createFakeWebSocketClass({ shouldSucceed: false })
    let nativeCalls = 0

    const transport = new AdmIpcTransport({
      defaultWsUrl: "ws://127.0.0.1:17890",
      nativeHost: "com.adm.downloader",
      sessionStorage: storage,
      WebSocketImpl: FakeWebSocket,
      connectNativeImpl: () => {
        nativeCalls++
        return createFakePort()
      },
    })

    try {
      transport.setEndpointTarget({
        id: "p1",
        name: "Portable",
        wsUrl: "ws://127.0.0.1:19877",
        authToken: "custom-tok",
      })
      await transport.connect()

      assert.equal(instances.length, 1)
      assert.equal(instances[0].url, "ws://127.0.0.1:19877/?token=custom-tok")
      assert.equal(nativeCalls, 0)
      assert.equal(transport.mode, "disconnected")
      assert.match(transport.lastError, /19877/)

      // Switching back to auto mode resumes Native Messaging bootstrap.
      transport.setEndpointTarget(null)
      await transport.connect()
      assert.equal(nativeCalls, 1)
      assert.equal(transport.mode, "native")
    } finally {
      transport.disconnect()
    }
  })
})
