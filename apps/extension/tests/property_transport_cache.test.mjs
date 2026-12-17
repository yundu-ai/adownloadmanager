import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { describe, it } from "node:test"

import * as fc from "fast-check"

const require = createRequire(import.meta.url)
const { AdmIpcTransport } = require("../background/ipc_transport.js")
const { PostRequestCache, extractMultipartBoundary } = require("../background/post_cache.js")
const { parseRawResponseHeaders } = require("../content/document.js")

function flushMicrotasks() {
  return new Promise((resolve) => setTimeout(resolve, 0))
}

function createManualPort() {
  const discListeners = []
  let disconnected = false
  return {
    get disconnected() {
      return disconnected
    },
    onMessage: { addListener: () => {} },
    onDisconnect: { addListener: (fn) => discListeners.push(fn) },
    postMessage: () => {},
    disconnect: () => {
      if (disconnected) return
      disconnected = true
      for (const fn of discListeners) fn()
    },
  }
}

function createManualWsFactory(getEpoch) {
  const sockets = []
  class ManualWebSocket {
    static OPEN = 1
    static CLOSED = 3
    constructor(url) {
      this.url = url
      this.readyState = 0
      this.closed = false
      this.createdEpoch = getEpoch()
      sockets.push(this)
    }
    triggerOpen() {
      if (this.closed || this.readyState !== 0) return
      this.readyState = ManualWebSocket.OPEN
      this.onopen?.()
    }
    triggerError() {
      if (this.closed) return
      this.readyState = ManualWebSocket.CLOSED
      this.closed = true
      this.onerror?.(new Error("err"))
      this.onclose?.()
    }
    triggerClose() {
      if (this.closed) return
      this.readyState = ManualWebSocket.CLOSED
      this.closed = true
      this.onclose?.()
    }
    send() {}
    close() {
      if (this.closed) return
      this.readyState = ManualWebSocket.CLOSED
      this.closed = true
      this.onclose?.()
    }
  }
  return { ManualWebSocket, sockets }
}

function assertTransportInvariants(transport) {
  assert.equal(Boolean(transport.ws && transport.port), false, "ws and port must never be active simultaneously")
  if (transport.mode === "ws") {
    assert.ok(transport.ws && !transport.port, "ws mode requires active ws and null port")
  } else if (transport.mode === "native") {
    assert.ok(transport.port && !transport.ws, "native mode requires active port and null ws")
  } else {
    assert.equal(transport.mode, "disconnected")
    assert.equal(transport.ws, null)
    assert.equal(transport.port, null)
  }
}

describe("P-38: AdmIpcTransport epoch isolation and single-active-channel invariants", () => {
  it("never lets stale connectEpoch overwrite active connection or activate ws and port together", async () => {
    const opArb = fc.oneof(
      fc.constant({ type: "connect" }),
      fc.constant({ type: "disconnect" }),
      fc.record({ type: fc.constant("setAuth"), token: fc.stringMatching(/^[a-z0-9]{4,10}$/) }),
      fc.constant({ type: "upgrade" }),
      fc.record({ type: fc.constant("wsOpen"), idx: fc.integer({ min: 0, max: 12 }) }),
      fc.record({ type: fc.constant("wsError"), idx: fc.integer({ min: 0, max: 12 }) }),
      fc.record({ type: fc.constant("wsClose"), idx: fc.integer({ min: 0, max: 12 }) }),
      fc.record({ type: fc.constant("portDisc"), idx: fc.integer({ min: 0, max: 12 }) }),
    )

    await fc.assert(
      fc.asyncProperty(fc.array(opArb, { minLength: 4, maxLength: 35 }), async (ops) => {
        let transport = null
        const ports = []
        const { ManualWebSocket, sockets } = createManualWsFactory(() => transport?.connectEpoch ?? 0)
        const storage = {
          val: null,
          async get(k) {
            return { [k]: this.val }
          },
          async set(obj) {
            this.val = Object.values(obj)[0]
          },
          async remove() {
            this.val = null
          },
        }

        transport = new AdmIpcTransport({
          defaultWsUrl: "ws://127.0.0.1:17890",
          nativeHost: "com.adm.downloader",
          sessionStorage: storage,
          WebSocketImpl: ManualWebSocket,
          connectNativeImpl: () => {
            const p = createManualPort()
            ports.push(p)
            return p
          },
          reconnectDelayMs: 60_000,
        })

        const pendingPromises = []
        for (const op of ops) {
          if (op.type === "connect") {
            pendingPromises.push(transport.connect())
          } else if (op.type === "disconnect") {
            transport.disconnect()
          } else if (op.type === "setAuth") {
            transport.setAuthConfig(op.token, "ws://127.0.0.1:17890")
          } else if (op.type === "upgrade") {
            pendingPromises.push(transport.upgradeToWebSocket(60_000))
          } else if (op.type === "wsOpen" && sockets.length > 0) {
            const ws = sockets[op.idx % sockets.length]
            const stale = ws.createdEpoch !== transport.connectEpoch
            ws.triggerOpen()
            await flushMicrotasks()
            if (stale) {
              assert.notEqual(transport.ws, ws, "stale epoch ws must never become active")
            }
          } else if (op.type === "wsError" && sockets.length > 0) {
            sockets[op.idx % sockets.length].triggerError()
          } else if (op.type === "wsClose" && sockets.length > 0) {
            sockets[op.idx % sockets.length].triggerClose()
          } else if (op.type === "portDisc" && ports.length > 0) {
            ports[op.idx % ports.length].disconnect()
          }
          await flushMicrotasks()
          assertTransportInvariants(transport)
        }

        for (const ws of sockets) ws.triggerClose()
        transport.disconnect()
        await Promise.allSettled(pendingPromises)
        assertTransportInvariants(transport)
      }),
      { numRuns: 100 },
    )
  })
})

function assertPostCacheInvariants(cache) {
  assert.ok(cache.order.size <= cache.maxEntries, `order.size ${cache.order.size} > ${cache.maxEntries}`)
  let sumBytes = 0
  let expectedWithReqId = 0
  for (const entry of cache.order) {
    sumBytes += entry.byteLength
    if (entry.requestId) {
      expectedWithReqId++
      assert.equal(cache.byRequestId.get(entry.requestId), entry, "byRequestId must point to entry in order")
    }
  }
  assert.equal(cache.totalBytes, sumBytes, "totalBytes must equal sum of byteLength")
  if (cache.order.size > 1) {
    assert.ok(cache.totalBytes <= cache.maxTotalBytes, `totalBytes ${cache.totalBytes} > ${cache.maxTotalBytes}`)
  }
  assert.equal(cache.byRequestId.size, expectedWithReqId, "byRequestId must not leak stale entries")

  const seenInUrl = new Set()
  for (const [url, queue] of cache.byUrl.entries()) {
    assert.ok(queue.length > 0, `empty queue for ${url}`)
    for (const entry of queue) {
      assert.equal(entry.url, url)
      assert.ok(cache.order.has(entry), "byUrl entry must exist in order")
      seenInUrl.add(entry)
    }
  }
  assert.equal(seenInUrl.size, cache.order.size, "byUrl and order must contain the exact same entries")
}

describe("P-39: PostRequestCache stateful invariants, FIFO ordering, and multipart consistency", () => {
  it("preserves size/byte budgets and index consistency across arbitrary command sequences", async () => {
    const cmdArb = fc.oneof(
      fc.record({
        type: fc.constant("recordRaw"),
        urlIdx: fc.integer({ min: 0, max: 4 }),
        reqId: fc.option(fc.stringMatching(/^r[0-9]{1,2}$/), { nil: null }),
        len: fc.integer({ min: 1, max: 400 }),
      }),
      fc.record({
        type: fc.constant("recordForm"),
        urlIdx: fc.integer({ min: 0, max: 4 }),
        reqId: fc.stringMatching(/^r[0-9]{1,2}$/),
        key: fc.stringMatching(/^[a-z]{1,6}$/),
        val: fc.stringMatching(/^[a-zA-Z0-9_-]{1,20}$/),
      }),
      fc.record({
        type: fc.constant("attach"),
        reqId: fc.stringMatching(/^r[0-9]{1,2}$/),
        ctKind: fc.constantFrom("json", "multipart-boundary", "multipart-auto", "urlencoded"),
        boundary: fc.stringMatching(/^[a-zA-Z0-9]{6,14}$/),
      }),
      fc.record({
        type: fc.constant("consumeUrl"),
        urlIdx: fc.integer({ min: 0, max: 4 }),
      }),
      fc.record({
        type: fc.constant("consumeReq"),
        reqId: fc.stringMatching(/^r[0-9]{1,2}$/),
      }),
      fc.record({
        type: fc.constant("prune"),
        offsetMs: fc.constantFrom(0, 500, 120_000),
      }),
    )

    await fc.assert(
      fc.property(
        fc.integer({ min: 2, max: 8 }),
        fc.integer({ min: 256, max: 1200 }),
        fc.array(cmdArb, { minLength: 5, maxLength: 40 }),
        (maxEntries, maxTotalBytes, cmds) => {
          const cache = new PostRequestCache({
            ttlMs: 60_000,
            maxEntries,
            maxBodyBytes: 1024,
            maxTotalBytes,
          })
          const urls = [0, 1, 2, 3, 4].map((i) => `https://api.example.com/export/${i}`)

          for (const cmd of cmds) {
            if (cmd.type === "recordRaw") {
              cache.record({
                method: "POST",
                url: urls[cmd.urlIdx],
                requestId: cmd.reqId,
                requestBody: { raw: [{ bytes: new Uint8Array(cmd.len).buffer }] },
              })
            } else if (cmd.type === "recordForm") {
              cache.record({
                method: "POST",
                url: urls[cmd.urlIdx],
                requestId: cmd.reqId,
                requestBody: { formData: { [cmd.key]: [cmd.val] } },
              })
            } else if (cmd.type === "attach") {
              const ct =
                cmd.ctKind === "json"
                  ? "application/json"
                  : cmd.ctKind === "multipart-boundary"
                    ? `multipart/form-data; boundary=${cmd.boundary}`
                    : cmd.ctKind === "multipart-auto"
                      ? "multipart/form-data"
                      : "application/x-www-form-urlencoded; charset=utf-8"
              cache.attachRequestHeaders({
                requestId: cmd.reqId,
                requestHeaders: [
                  { name: "Content-Type", value: ct },
                  { name: "X-CSRF-Token", value: "tok-1" },
                ],
              })
            } else if (cmd.type === "consumeUrl") {
              cache.consume(urls[cmd.urlIdx], null, null)
            } else if (cmd.type === "consumeReq") {
              cache.consume(null, null, cmd.reqId)
            } else if (cmd.type === "prune") {
              cache.prune(Date.now() + cmd.offsetMs)
            }
            assertPostCacheInvariants(cache)
          }

          cache.prune(Date.now() + 120_000)
          assertPostCacheInvariants(cache)
        },
      ),
      { numRuns: 150 },
    )
  })

  it("enforces FIFO ordering per URL and multipart/form-data body/header protocol consistency", async () => {
    await fc.assert(
      fc.property(
        fc.array(fc.stringMatching(/^[a-z0-9]{1,12}$/), { minLength: 2, maxLength: 8 }),
        fc.stringMatching(/^[a-zA-Z0-9_-]{4,16}$/),
        fc.boolean(),
        (tokens, boundary, provideBoundary) => {
          const cache = new PostRequestCache({
            ttlMs: 60_000,
            maxEntries: 32,
            maxBodyBytes: 4096,
            maxTotalBytes: 65536,
          })
          const url = "https://api.example.com/download"

          tokens.forEach((tok, idx) => {
            const reqId = `req-${idx}`
            cache.record({
              method: "POST",
              url,
              requestId: reqId,
              requestBody: { formData: { token: [tok] } },
            })
            if (idx === 0) {
              cache.attachRequestHeaders({
                requestId: reqId,
                requestHeaders: [
                  {
                    name: "Content-Type",
                    value: provideBoundary ? `multipart/form-data; boundary=${boundary}` : "multipart/form-data",
                  },
                ],
              })
            }
          })

          const consumed = tokens.map(() => cache.consume(url, null, null))
          assert.equal(consumed.every(Boolean), true)

          const first = consumed[0]
          assert.equal(first.isMultipart, true)
          assert.equal(first.isFormEncoded, false)
          const effectiveBoundary = extractMultipartBoundary(first.headers["Content-Type"])
          assert.ok(effectiveBoundary, "multipart Content-Type must carry boundary")
          if (provideBoundary) assert.equal(effectiveBoundary, boundary)
          const firstDecoded = Buffer.from(first.postBodyB64, "base64").toString("utf8")
          assert.ok(firstDecoded.includes(`--${effectiveBoundary}\r\n`))
          assert.ok(firstDecoded.includes(`--${effectiveBoundary}--\r\n`))
          assert.ok(firstDecoded.includes(tokens[0]))

          for (let i = 1; i < tokens.length; i++) {
            const decoded = Buffer.from(consumed[i].postBodyB64, "base64").toString("utf8")
            assert.equal(decoded, `token=${tokens[i]}`)
          }
          assert.equal(cache.consume(url, null, null), null)
        },
      ),
      { numRuns: 150 },
    )
  })
})

describe("P-42: XHR getAllResponseHeaders() parsing", () => {
  it("preserves colons in values, lowercases trimmed keys, applies first-wins, and ignores malformed lines", async () => {
    const keyArb = fc.stringMatching(/^[a-zA-Z][a-zA-Z0-9-]{0,16}$/)
    const valArb = fc.stringMatching(/^[a-zA-Z0-9:;.,/_ =<>-]{1,32}$/).map((s) => s.trim() || "v")
    const entryArb = fc.oneof(
      fc.record({
        valid: fc.constant(true),
        key: keyArb,
        val: valArb,
        padL: fc.constantFrom("", " ", "\t"),
        padR: fc.constantFrom("", " "),
      }),
      fc.record({
        valid: fc.constant(false),
        rawLine: fc.constantFrom("", "   ", "malformed-without-colon", ":no-key", "   :blank-key"),
      }),
    )

    await fc.assert(
      fc.property(fc.array(entryArb, { minLength: 1, maxLength: 20 }), fc.constantFrom("\r\n", "\n"), (lines, sep) => {
        const expected = Object.create(null)
        const rawLines = lines.map((line) => {
          if (!line.valid) return line.rawLine
          const normKey = line.key.trim().toLowerCase()
          if (expected[normKey] === undefined) {
            expected[normKey] = line.val.trim()
          }
          return `${line.padL}${line.key}${line.padR}:${line.padL}${line.val}${line.padR}`
        })

        const parsed = parseRawResponseHeaders(rawLines.join(sep))
        assert.deepEqual(Object.keys(parsed).toSorted(), Object.keys(expected).toSorted())
        for (const [k, v] of Object.entries(expected)) {
          assert.equal(parsed[k], v)
        }
      }),
      { numRuns: 200 },
    )
  })
})
