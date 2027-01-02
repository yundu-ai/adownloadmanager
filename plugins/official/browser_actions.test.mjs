import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { createRequire } from "node:module"
import test from "node:test"
import { runInNewContext } from "node:vm"

const require = createRequire(import.meta.url)
const { projectRecord } = require("../../apps/extension/content/document.js")
const { collectFieldsForRule } = require("../../apps/extension/media/capture_engine.js")
const { select, page, network } = require("../../apps/extension/media/browser_actions.js")
const rules = ["rednote", "telegram"].map((site) => ({
  ...require(`./${site}-capture/manifest.json`).capture, plugin_id: site,
}))
function detectSupportedVideoPage(href, playing) {
  return page(select(rules, href)[0], href, playing)
}

async function enrich(site, ctx) {
  const dir = new URL(`./${site}-capture/`, import.meta.url)
  const rule = JSON.parse(readFileSync(new URL("manifest.json", dir))).capture
  const js = readFileSync(new URL("plugin.js", dir), "utf8")
  const enrichHook = runInNewContext(js + "\non_capture_enrich")
  return enrichHook(collectFieldsForRule(rule, ctx))
}

test("selects the URL note and preserves the signed page URL", async () => {
  const pageUrl = "https://www.xiaohongshu.com/explore/abc?xsec_token=test"
  assert.equal(detectSupportedVideoPage(pageUrl).url, pageUrl)
  const note = { noteId: "abc", user: { nickname: "作者" }, title: "标题", secret: "unused" }
  const state = { note: { currentNoteId: "old", noteDetailMap: { abc: { note } } } }
  const admNote = projectRecord(state, "/explore/abc", select(rules, pageUrl)[0].projection)
  assert.deepEqual(admNote, { id: "abc", title: "标题", author: "作者" })
  const result = await enrich("rednote", { pageUrl, globals: { __INITIAL_STATE__: admNote } })
  assert.equal(result.filename, "作者 - 标题.mp4")
  assert.equal(result.metadata.note_id, "abc")
})

test("uses the playing Telegram post for channel pages", async (t) => {
  const pageUrl = "https://t.me/s/news"
  const video = { paused: false, closest: () => ({ getAttribute: () => "news/42" }) }
  globalThis.document = { querySelectorAll: () => [video] }
  t.after(() => delete globalThis.document)
  assert.equal(detectSupportedVideoPage(pageUrl, video).url, "https://t.me/news/42")
  assert.equal(detectSupportedVideoPage("https://t.me/c/1/2"), null)
  const container = { querySelector: (sel) => ({
    getAttribute: () => "https://t.me/news/42",
    textContent: sel.includes("owner") ? "News" : "Daily",
  }) }
  const result = await enrich("telegram", { pageUrl, activeContext: { container } })
  assert.equal(result.filename, "News - 42 - Daily.mp4")
})

test("identifies extensionless CDN streams without matching lookalikes", () => {
  const kind = (url) => network(rules, url, url.includes("xhscdn") ? "https://www.xiaohongshu.com" : "https://t.me")
  for (const url of ["https://sns.xhscdn.com/stream/xyz", "https://cdn1.cdn-telegram.org/file/x", "https://telesco.pe/video/x"]) {
    assert.ok(kind(url))
  }
  assert.ok(!kind("https://fake-xhscdn.com/stream/x"))
})

test("RED feed preserves signed query and extracts the active note ID", async () => {
  const id = "6b1bdd87000000000902c3cb"
  const pageUrl = `https://www.xiaohongshu.com/red_video/${id}?xsec_token=test&xsec_source=pc_dual_feed`
  assert.equal(detectSupportedVideoPage(pageUrl).url, pageUrl.replace("/red_video/", "/explore/"))
  const result = await enrich("rednote", { pageUrl })
  assert.equal(result.metadata.note_id, id)
})

test("disabled or removed rules own no routes or local playback actions", () => {
  for (const href of ["https://web.telegram.org/k/", "https://www.xiaohongshu.com/explore/abc", "https://t.me/news/42"]) {
    assert.equal(select(rules, href).length, 1)
    assert.deepEqual(select([], href), [])
    assert.deepEqual(select(rules.map((r) => ({ ...r, enabled: false })), href), [])
  }
  assert.equal(select(rules, "https://web.telegram.org/a/")[0].local_video.blob, true)
  assert.deepEqual(select(rules, "https://web.telegram.org/settings"), [])
  assert.ok(!network([], "https://sns.xhscdn.com/stream/xyz", "https://www.xiaohongshu.com"))
})
