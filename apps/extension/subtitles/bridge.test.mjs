import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { describe, it } from "node:test"

const require = createRequire(import.meta.url)
globalThis.AdmMediaFilter = require("../media/filter.js")
globalThis.AdmProxy = { detectProxyOverrideForUrl: async () => null }
globalThis.collectBrowserCookies = async () => null
const { AdmSubtitleBridge } = require("./bridge.js")

const flush = () => new Promise((resolve) => setTimeout(resolve, 10))
const replyAsync = (promise, sendResponse) => {
  Promise.resolve(promise)
    .then((res) => sendResponse(res))
    .catch((err) => sendResponse({ ok: false, error: String(err) }))
}

describe("ADM subtitle entry routing", () => {
  it("routes popup_download_media subtitle entries to download_subtitles instead of download_file", async () => {
    const requests = []
    const subBridge = new AdmSubtitleBridge({
      mode: "ws",
      replyAsync,
      request: async (body) => {
        requests.push(body)
        return {
          type: "subtitles_download_result",
          task_ids: ["t1"],
          output_paths: ["C:/dl/Movie Night.und.srt"],
          bilingual_output_path: null,
          fallback_used: null,
          downsub_url: null,
        }
      },
    })
    let response = null
    const handled = subBridge.handleMessage(
      {
        kind: "popup_download_media",
        mediaUrl: "https://cdn.test/subs/movie.en.vtt",
        mediaKind: "vtt",
        pageTitle: "Movie Night",
        pageUrl: "https://site.test/watch/1",
      },
      {},
      (res) => {
        response = res
      },
    )
    assert.deepEqual(handled, { handled: true, async: true })
    await flush()
    assert.equal(requests.length, 1)
    assert.equal(requests[0].type, "download_subtitles")
    assert.equal(requests[0].tracks.length, 1)
    assert.equal(requests[0].tracks[0].url, "https://cdn.test/subs/movie.en.vtt")
    assert.equal(requests[0].tracks[0].format_hint, "vtt")
    assert.equal(requests[0].page_url, "https://site.test/watch/1")
    assert.equal(response.ok, true)
    assert.equal(response.accepted, true)
    assert.equal(response.subtitle, true)
    assert.equal(response.taskId, "t1")
  })

  it("surfaces a clear fallback signal when the daemon only returns a DownSub url", async () => {
    const subBridge = new AdmSubtitleBridge({
      mode: "ws",
      replyAsync,
      request: async () => ({
        type: "subtitles_download_result",
        task_ids: [],
        output_paths: [],
        bilingual_output_path: null,
        fallback_used: "downsub",
        downsub_url: "https://downsub.com/?url=https%3A%2F%2Fsite.test%2Fwatch%2F1",
      }),
    })
    let response = null
    subBridge.handleMessage(
      {
        kind: "popup_download_media",
        mediaUrl: "https://cdn.test/subs/gone.vtt",
        mediaKind: "vtt",
        pageTitle: "Gone",
        pageUrl: "https://site.test/watch/1",
      },
      {},
      (res) => {
        response = res
      },
    )
    await flush()
    assert.equal(response.ok, false)
    assert.equal(response.subtitle, true)
    assert.equal(response.downsubRecommended, true)
    assert.match(response.downsubUrl, /downsub\.com/)
  })

  it("leaves regular media downloads for the existing background handler", () => {
    const subBridge = new AdmSubtitleBridge({
      mode: "ws",
      replyAsync,
      request: async () => {
        throw new Error("should not call")
      },
    })
    const handled = subBridge.handleMessage(
      {
        kind: "popup_download_media",
        mediaUrl: "https://cdn.test/clips/clip.mp4",
        mediaKind: "mp4",
        mime: "video/mp4",
      },
      {},
      () => {},
    )
    assert.deepEqual(handled, { handled: false, async: false })
  })
})
