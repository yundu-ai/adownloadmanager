import assert from "node:assert/strict"
import fs from "node:fs"
import { createRequire } from "node:module"
import path from "node:path"
import { describe, it } from "node:test"
import { fileURLToPath } from "node:url"
import vm from "node:vm"

const require = createRequire(import.meta.url)
const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
const source = fs.readFileSync(path.join(extDir, "content/shadow_panel.js"), "utf8")
const panelModel = require("../content/panel_model.js")

function loadPanel({ topIsSelf }) {
  const store = new Map()
  const elements = new Map()
  const appended = []
  const barRect = { left: 1124, top: 16, right: 1264, bottom: 48, width: 140, height: 32 }
  const windowListeners = new Map()
  const dispatchWindow = (type, ev = {}) => {
    for (const fn of windowListeners.get(type) || []) {
      fn({ stopPropagation() {}, preventDefault() {}, ...ev })
    }
  }

  function mkStub(cls) {
    const listeners = new Map()
    const classes = new Set()
    const obj = {
      cls,
      title: "",
      textContent: "",
      style: {},
      classList: {
        add: (c) => classes.add(c),
        remove: (c) => classes.delete(c),
        toggle: (c, v) => (v ? classes.add(c) : classes.delete(c)),
        contains: (c) => classes.has(c),
      },
      captureCalls: 0,
      releaseCalls: 0,
      setPointerCapture() {
        obj.captureCalls += 1
      },
      releasePointerCapture() {
        obj.releaseCalls += 1
      },
      getBoundingClientRect: () => ({ ...barRect }),
      addEventListener(type, fn) {
        if (!listeners.has(type)) listeners.set(type, [])
        listeners.get(type).push(fn)
      },
      dispatch(type, ev = {}) {
        for (const fn of listeners.get(type) || [])
          fn({ stopPropagation() {}, preventDefault() {}, ...ev })
      },
      appendChild() {},
    }
    elements.set(cls, obj)
    return obj
  }

  const hostEl = {
    style: {},
    isConnected: false,
    attachShadow() {
      const map = {}
      for (const sel of [
        ".adm-wrap",
        ".adm-bar",
        ".adm-drag-handle",
        ".adm-btn",
        ".adm-hide-btn",
        ".adm-toast",
        ".adm-menu",
      ]) {
        map[sel] = mkStub(sel)
      }
      return { innerHTML: "", querySelector: (sel) => map[sel] }
    },
  }

  const sandbox = {
    console,
    setTimeout: () => 1,
    clearTimeout() {},
    queueMicrotask: (fn) => fn(),
    requestAnimationFrame: (fn) => {
      fn()
      return 1
    },
    cancelAnimationFrame() {},
    MutationObserver: class {
      observe() {}
      disconnect() {}
    },
    AdmPanelModel: panelModel,
    innerWidth: 1280,
    innerHeight: 720,
    localStorage: {
      getItem: (k) => (store.has(k) ? store.get(k) : null),
      setItem: (k, v) => store.set(k, String(v)),
      removeItem: (k) => store.delete(k),
    },
    location: { href: "https://video.example.test/embed/123", hostname: "video.example.test" },
    document: {
      title: "Embedded video",
      documentElement: {
        appendChild(child) {
          appended.push(child)
          child.isConnected = true
        },
      },
      body: {},
      fullscreenElement: null,
      createElement: (tag) => (tag === "adm-download-panel" ? hostEl : mkStub(tag)),
      getElementsByTagName: () => [],
      addEventListener() {},
      removeEventListener() {},
    },
    addEventListener(type, fn) {
      if (!windowListeners.has(type)) windowListeners.set(type, [])
      windowListeners.get(type).push(fn)
    },
    removeEventListener(type, fn) {
      const list = windowListeners.get(type)
      if (list) windowListeners.set(type, list.filter((item) => item !== fn))
    },
    chrome: { i18n: { getMessage: () => "" }, runtime: { sendMessage: async () => ({}) } },
  }
  sandbox.window = sandbox
  sandbox.globalThis = sandbox
  sandbox.top = topIsSelf ? sandbox : {}
  vm.runInNewContext(source, sandbox)
  return { sandbox, elements, appended, hostEl, store, dispatchWindow }
}

describe("ADM Extension floating panel frame ownership", () => {
  it("does not mount a duplicate panel in child iframes", () => {
    const child = loadPanel({ topIsSelf: false })
    assert.equal(child.sandbox.__adm_floating_bar__, undefined)
    assert.equal(child.appended.length, 0)
  })

  it("stays visible and draggable across the whole top viewport without a local video", () => {
    const top = loadPanel({ topIsSelf: true })
    const bar = top.sandbox.__adm_floating_bar__
    assert.ok(bar)
    bar.addMedia({
      mediaUrl: "https://cdn.example.test/embed/master.m3u8",
      mediaKind: "hls",
      pageUrl: top.sandbox.location.href,
    })

    assert.equal(top.hostEl.style.display, "block")
    assert.equal(top.hostEl.style.top, "16px")
    assert.equal(top.hostEl.style.right, "16px")
    assert.equal(top.hostEl.style.left, "auto")

    let clicks = 0
    bar.onButtonClick = () => {
      clicks += 1
    }
    const barEl = top.elements.get(".adm-bar")
    const btnEl = top.elements.get(".adm-btn")
    btnEl.dispatch("click")
    assert.equal(clicks, 1)

    barEl.dispatch("pointerdown", {
      button: 0,
      pointerType: "mouse",
      pointerId: 1,
      clientX: 1140,
      clientY: 28,
      target: btnEl,
    })
    assert.equal(
      barEl.captureCalls,
      0,
      "pointerdown must not capture the pointer before a drag starts, or browser click retargeting breaks the ADM button",
    )
    top.dispatchWindow("pointermove", { pointerId: 1, clientX: 120, clientY: 600 })
    assert.equal(barEl.captureCalls, 1)
    top.dispatchWindow("pointerup", { pointerId: 1, clientX: 120, clientY: 600 })

    assert.deepEqual(bar.customPos, { left: 104, top: 588 })
    assert.equal(top.hostEl.style.left, "104px")
    assert.equal(top.hostEl.style.top, "588px")
    assert.equal(top.hostEl.style.right, "auto")

    btnEl.dispatch("click")
    assert.equal(clicks, 1, "the click immediately after a drag must be swallowed")
    btnEl.dispatch("click")
    assert.equal(clicks, 2)
  })
})
