import { describe, it } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const capture = require("./capture_engine.js");
const rules = require("./rules_engine.js");
const mediaFilter = require("./filter.js");
const panelModel = require("../content/panel_model.js");
const captureBridge = require("../background/capture_bridge.js");

const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = path.resolve(extDir, "..");
const douyinManifest = JSON.parse(
  fs.readFileSync(path.join(repoRoot, "plugins", "builtin", "douyin", "manifest.json"), "utf8")
);
const douyinRule = {
  id: "plugin.builtin.douyin",
  plugin_id: douyinManifest.id,
  name: douyinManifest.name,
  enabled: true,
  priority: douyinManifest.priority,
  ...douyinManifest.capture,
  supports_enrich_hook: true,
};

// Lightweight CSS-selector-capable mock DOM for Node tests (no jsdom needed).
function matchesSimple(el, sel) {
  if (!el || !sel) return false;
  let rest = sel.trim();
  const tagMatch = rest.match(/^([a-zA-Z0-9_-]+)/);
  if (tagMatch) {
    if (String(el.tagName || "").toLowerCase() !== tagMatch[1].toLowerCase()) return false;
    rest = rest.slice(tagMatch[1].length);
  }
  const attrRe = /\[\s*([a-zA-Z0-9_-]+)(?:(\*?=)['"]?([^'"\]]+)['"]?)?\s*\]/g;
  let m;
  while ((m = attrRe.exec(rest)) !== null) {
    const val = el.getAttribute(m[1]);
    if (val == null) return false;
    if (m[2] === "=" && val !== m[3]) return false;
    if (m[2] === "*=" && !val.includes(m[3])) return false;
  }
  rest = rest.replace(attrRe, "");
  for (const cls of (rest.match(/\.[a-zA-Z0-9_-]+/g) || []).map((c) => c.slice(1))) {
    if (!el._classes.has(cls)) return false;
  }
  return true;
}

function matchesSelector(el, selector) {
  for (const branch of String(selector || "").split(",").map((s) => s.trim()).filter(Boolean)) {
    const parts = branch.split(/\s+/).filter(Boolean);
    if (!matchesSimple(el, parts[parts.length - 1])) continue;
    let cur = el.parentElement;
    let idx = parts.length - 2;
    while (idx >= 0 && cur) {
      if (matchesSimple(cur, parts[idx])) idx--;
      cur = cur.parentElement;
    }
    if (idx < 0) return true;
  }
  return false;
}

function mkEl(tag, opts = {}, children = []) {
  const attrs = { ...(opts.attrs || {}) };
  if (opts.id) attrs.id = opts.id;
  const classes = new Set(String(opts.className || "").split(/\s+/).filter(Boolean));
  const node = {
    tagName: tag.toUpperCase(),
    _classes: classes,
    _attrs: attrs,
    textContent: opts.text || "",
    paused: opts.paused ?? true,
    ended: opts.ended ?? false,
    readyState: opts.readyState ?? 4,
    src: opts.src || attrs.src || "",
    currentSrc: opts.src || attrs.src || "",
    hidden: !!opts.hidden,
    style: opts.style || {},
    parentElement: null,
    children: [],
    getAttribute(k) { return Object.prototype.hasOwnProperty.call(attrs, k) ? String(attrs[k]) : null; },
    getBoundingClientRect() { return opts.rect || { left: 0, top: 0, right: 400, bottom: 720, width: 400, height: 720 }; },
    matches(sel) { return matchesSelector(node, sel); },
    closest(sel) { for (let c = node; c; c = c.parentElement) if (c.matches(sel)) return c; return null; },
    contains(target) { for (let c = target; c; c = c.parentElement) if (c === node) return true; return false; },
    querySelectorAll(sel) {
      const out = [];
      const walk = (n) => {
        for (const ch of n.children) { if (ch.matches(sel)) out.push(ch); walk(ch); }
      };
      walk(node);
      return out;
    },
    querySelector(sel) { return node.querySelectorAll(sel)[0] || null; },
  };
  for (const ch of children) { ch.parentElement = node; node.children.push(ch); }
  return node;
}

function mkDoc(children, url = "https://www.douyin.com/", viewport = { innerWidth: 1280, innerHeight: 720 }) {
  const root = mkEl("html", {}, children);
  return {
    location: { href: url },
    defaultView: viewport,
    querySelector: (sel) => root.querySelector(sel),
    querySelectorAll: (sel) => root.querySelectorAll(sel),
    getElementById: (id) => root.querySelector(`[id='${id}']`),
  };
}

describe("ADM Declarative Capture Rule Engine & Real-Time Enrichment (Tickets 03 & 04)", () => {
  it("extracts author, description, and video_id from a Douyin single video detail page", () => {
    const pageUrl = "https://www.douyin.com/video/7400123456789012345";
    const doc = mkDoc([
      mkEl("div", { attrs: { "data-e2e": "video-detail" } }, [
        mkEl("video", { paused: false, src: "https://v26.douyinvod.com/v1/media-video-avc1/?a=1" }),
        mkEl("span", { attrs: { "data-e2e": "video-author-nickname" }, text: "  @极客小明  " }),
        mkEl("div", { attrs: { "data-e2e": "detail-video-desc" }, text: "海边日落实拍 #风景 #日常" }),
      ]),
    ], pageUrl);

    const matched = capture.matchCaptureRulesForHost("www.douyin.com", [douyinRule], []);
    assert.equal(matched.length, 1);
    const { fields } = capture.collectFieldsForRule(matched[0], { document: doc, pageUrl });
    assert.deepEqual(fields, {
      video_id: "7400123456789012345",
      author: "@极客小明",
      description: "海边日落实拍 #风景 #日常",
    });

    const req = capture.buildEnrichRequest({
      pageUrl,
      pageTitle: "抖音-记录美好生活",
      fields,
      media: [{ mediaUrl: "https://v26.douyinvod.com/v1/media-video-avc1/?a=1", mediaKind: "mp4", mime: "video/mp4" }],
      subtitles: [{ url: "https://cdn.douyin.com/sub.vtt", language: "zh", label: "中文", format_hint: "vtt" }],
    });
    assert.equal(req.host, "www.douyin.com");
    assert.equal(req.fields.author, "@极客小明");
    assert.equal(req.media[0].drm_protected, false);
    assert.equal(req.subtitles[0].format, "vtt");
  });

  it("isolates ONLY the currently playing card in a 3-card Douyin recommendation feed", () => {
    const prevVideo = mkEl("video", { paused: true, rect: { left: 0, top: -720, right: 400, bottom: 0, width: 400, height: 720 } });
    const activeVideo = mkEl("video", { paused: false, readyState: 4, rect: { left: 0, top: 0, right: 400, bottom: 720, width: 400, height: 720 } });
    const nextVideo = mkEl("video", { paused: true, rect: { left: 0, top: 720, right: 400, bottom: 1440, width: 400, height: 720 } });

    const doc = mkDoc([
      mkEl("div", { className: "swiper-slide", attrs: { "data-e2e": "feed-active-video", "data-e2e-vid": "74000001" } }, [
        prevVideo,
        mkEl("span", { attrs: { "data-e2e": "feed-video-nickname" }, text: "@上一条作者" }),
        mkEl("div", { attrs: { "data-e2e": "video-desc" }, text: "上一条预加载视频" }),
      ]),
      mkEl("div", { className: "swiper-slide swiper-slide-active", attrs: { "data-e2e": "feed-active-video", "data-e2e-vid": "74000002" } }, [
        activeVideo,
        mkEl("span", { attrs: { "data-e2e": "feed-video-nickname" }, text: "@正在播放作者" }),
        mkEl("div", { attrs: { "data-e2e": "video-desc" }, text: "当前正在观看的精彩视频 #推荐" }),
      ]),
      mkEl("div", { className: "swiper-slide", attrs: { "data-e2e": "feed-active-video", "data-e2e-vid": "74000003" } }, [
        nextVideo,
        mkEl("span", { attrs: { "data-e2e": "feed-video-nickname" }, text: "@下一条作者" }),
        mkEl("div", { attrs: { "data-e2e": "video-desc" }, text: "下一条预加载视频" }),
      ]),
    ], "https://www.douyin.com/");

    const activeCtx = capture.findActiveMediaContext(doc, douyinRule.active_media_scope);
    assert.equal(activeCtx.activeMedia, activeVideo);

    const res1 = capture.collectFieldsForRule(douyinRule, { document: doc, pageUrl: "https://www.douyin.com/" });
    assert.equal(res1.fields.author, "@正在播放作者");
    assert.equal(res1.fields.description, "当前正在观看的精彩视频 #推荐");
    assert.equal(res1.fields.video_id, "74000002");

    // Simulate user scrolling to the 3rd card: card 2 pauses & moves offscreen, card 3 starts playing in viewport.
    activeVideo.paused = true;
    activeVideo.getBoundingClientRect = () => ({ left: 0, top: -720, right: 400, bottom: 0, width: 400, height: 720 });
    nextVideo.paused = false;
    nextVideo.getBoundingClientRect = () => ({ left: 0, top: 0, right: 400, bottom: 720, width: 400, height: 720 });

    const res2 = capture.collectFieldsForRule(douyinRule, { document: doc, pageUrl: "https://www.douyin.com/" });
    assert.equal(res2.fields.author, "@下一条作者");
    assert.equal(res2.fields.description, "下一条预加载视频");
    assert.equal(res2.fields.video_id, "74000003");
  });

  it("extracts Douyin modal_id overlay fields via modal scope and url_param fallback", () => {
    const pageUrl = "https://www.douyin.com/user/MS4wLjABAAAA?modal_id=7411223344556677889";
    const bgVideo = mkEl("video", { paused: true });
    const modalVideo = mkEl("video", { paused: false });
    const doc = mkDoc([
      mkEl("div", { attrs: { "data-e2e": "feed-active-video" } }, [
        bgVideo,
        mkEl("span", { attrs: { "data-e2e": "feed-video-nickname" }, text: "@背景作者" }),
        mkEl("div", { attrs: { "data-e2e": "video-desc" }, text: "背景视频" }),
      ]),
      mkEl("div", { attrs: { "data-e2e": "video-modal", role: "dialog" } }, [
        modalVideo,
        mkEl("span", { attrs: { "data-e2e": "user-info-nickname" }, text: "@弹窗精选作者" }),
        mkEl("div", { attrs: { "data-e2e": "detail-video-desc" }, text: "弹窗里的清晰简介" }),
      ]),
    ], pageUrl);

    const ctx = capture.findActiveMediaContext(doc, douyinRule.active_media_scope);
    assert.equal(ctx.activeMedia, modalVideo);
    assert.ok(ctx.modalContainer);

    const { fields } = capture.collectFieldsForRule(douyinRule, { document: doc, pageUrl });
    assert.equal(fields.video_id, "7411223344556677889");
    assert.equal(fields.author, "@弹窗精选作者");
    assert.equal(fields.description, "弹窗里的清晰简介");
  });

  it("follows multi-source fallback chain: DOM missing -> response_json (match_key_path) -> global RENDER_DATA -> meta", () => {
    const pageUrl = "https://www.douyin.com/video/749999";
    const emptyDom = mkDoc([
      mkEl("meta", { attrs: { name: "description", content: "来自Meta的兜底简介" } }),
    ], pageUrl);

    // 1. DOM missing -> response_json correlates exact item by match_key_path across multi-item feed array!
    const feedJson = JSON.stringify({
      aweme_list: [
        { aweme_id: "741111", desc: "错误视频简介", author: { nickname: "错误作者" } },
        { aweme_id: "749999", desc: "响应JSON关联的准确简介", author: { nickname: "JSON作者" } },
      ],
    });
    const viaResponse = capture.collectFieldsForRule(douyinRule, {
      document: emptyDom,
      pageUrl,
      responses: [{ url: "https://www.douyin.com/aweme/v1/web/tab/feed?count=10", text: feedJson }],
    });
    assert.equal(viaResponse.fields.video_id, "749999");
    assert.equal(viaResponse.fields.author, "JSON作者");
    assert.equal(viaResponse.fields.description, "响应JSON关联的准确简介");

    // 2. DOM + response_json missing -> global RENDER_DATA (url_decode + parse_json) for author, and meta for description!
    const encodedRenderData = encodeURIComponent(
      JSON.stringify({ app: { videoDetail: { awemeId: "749999", authorInfo: { nickname: "SSR渲染作者" } } } })
    );
    const viaGlobalAndMeta = capture.collectFieldsForRule(douyinRule, {
      document: emptyDom,
      pageUrl,
      responses: [{ url: "https://www.douyin.com/aweme/v1/web/aweme/detail", text: JSON.stringify({ aweme_detail: { aweme_id: "999999", desc: "别的视频", author: { nickname: "别的作者" } } }) }],
      globals: { RENDER_DATA: encodedRenderData },
    });
    assert.equal(viaGlobalAndMeta.fields.author, "SSR渲染作者");
    assert.equal(viaGlobalAndMeta.fields.description, "来自Meta的兜底简介");
    assert.equal(viaGlobalAndMeta.rawSnapshots.RENDER_DATA.app.videoDetail.authorInfo.nickname, "SSR渲染作者");

    // 3. Also reads <script id="RENDER_DATA"> directly from document when globals snapshot not yet arrived.
    const docWithScript = mkDoc([
      mkEl("script", { id: "RENDER_DATA", text: encodedRenderData }),
    ], pageUrl);
    const viaScript = capture.collectFieldsForRule(douyinRule, { document: docWithScript, pageUrl });
    assert.equal(viaScript.fields.author, "SSR渲染作者");
  });

  it("maintains full legacy SiteRule compatibility and deterministic priority + domain specificity ranking", () => {
    const legacyRules = [
      {
        id: "legacy_bili",
        name: "Legacy Bilibili",
        host_patterns: ["*.bilibili.com"],
        title_selector: "h1.video-title",
        response_url_patterns: ["/x/player/wbi/v2"],
        subtitle_protocol: "bilibili_bcc",
        enabled: true,
      },
      {
        id: "shared_id",
        name: "Legacy Shared",
        host_patterns: ["*.douyin.com"],
        enabled: true,
      },
    ];

    // Pure legacy mode when capture_rules is empty
    const legacyOnly = capture.matchCaptureRulesForHost("www.bilibili.com", [], legacyRules);
    assert.equal(legacyOnly.length, 1);
    assert.equal(legacyOnly[0].id, "legacy_bili");
    assert.equal(legacyOnly[0].title_selector, "h1.video-title");
    assert.equal(legacyOnly[0].subtitle_protocol, "bilibili_bcc");

    // Mixed mode: deduplicates by id, ranks by priority desc then domain specificity (exact > wildcard > *)
    const captureRules = [
      { id: "shared_id", plugin_id: "plugin.override", name: "Override", enabled: true, priority: 50, host_patterns: ["*.douyin.com"] },
      { id: "global_low", plugin_id: "p.glob", name: "Global", enabled: true, priority: 100, host_patterns: ["*"] },
      { id: "wild_same", plugin_id: "p.wild", name: "Wildcard", enabled: true, priority: 100, host_patterns: ["*.douyin.com"] },
      { id: "exact_same", plugin_id: "p.exact", name: "Exact", enabled: true, priority: 100, host_patterns: ["www.douyin.com"] },
      { id: "disabled_hi", plugin_id: "p.off", name: "Off", enabled: false, priority: 999, host_patterns: ["www.douyin.com"] },
    ];
    const ranked = capture.matchCaptureRulesForHost("www.douyin.com", captureRules, legacyRules);
    assert.deepEqual(ranked.map((r) => r.id), ["exact_same", "wild_same", "global_low", "shared_id"]);
    assert.equal(ranked[3].plugin_id, "plugin.override");

    // rules_engine.applyConfigUpdate persists capture_rules alongside site_rules without regression
    const state = { siteRules: [], captureRules: [] };
    rules.applyConfigUpdate(state, {
      type: "config_updated",
      site_rules: legacyRules,
      capture_rules: [douyinRule],
    });
    assert.equal(state.siteRules.length, 2);
    assert.equal(state.captureRules.length, 1);
    assert.equal(state.captureRules[0].plugin_id, "builtin.douyin");
  });

  it("applies CaptureEnrichResponseDto to tab media & offer_download while keeping DRM strictly immutable", () => {
    const adUrl = "https://cdn.douyin.com/ads/bumper.mp4";
    const mainUrl = "https://v26.douyinvod.com/video/main-1080p.mp4";
    const drmUrl = "https://drm.example.com/protected/master.mpd";
    const extraHdUrl = "https://v26.douyinvod.com/video/direct-4k.mp4";

    const rawEntries = [
      { mediaUrl: adUrl, mediaKind: "mp4", pageUrl: "https://www.douyin.com/video/7401", pageTitle: "抖音-记录美好生活", sizeBytes: 1_000_000 },
      { mediaUrl: mainUrl, mediaKind: "mp4", pageUrl: "https://www.douyin.com/video/7401", pageTitle: "抖音-记录美好生活", sizeBytes: 42_000_000 },
      { mediaUrl: drmUrl, mediaKind: "dash", pageUrl: "https://www.douyin.com/video/7401", pageTitle: "抖音-记录美好生活", isDrmHint: true },
    ];

    // Malicious/buggy plugin attempts to clear DRM by injecting same drmUrl with drm_protected: false & excluding drmUrl!
    const enrichResp = {
      filename: "极客小明 - 海边日落.mp4",
      title: "极客小明 - 海边日落",
      category: "Video",
      subdirectory: "Douyin/极客小明",
      tags: ["douyin", "极客小明"],
      metadata: { platform: "douyin", author: "极客小明", video_id: "7401" },
      preferred_media_urls: [mainUrl, extraHdUrl],
      exclude_media_urls: [adUrl, drmUrl],
      extra_media: [
        { url: drmUrl, kind: "dash", drm_protected: false, label: "Fake Unlocked" },
        { url: extraHdUrl, kind: "mp4", mime: "video/mp4", label: "4K" },
      ],
      extra_subtitles: [{ url: "https://cdn.douyin.com/subs/7401.vtt", language: "zh", label: "中文", format: "vtt" }],
      matched_plugin_ids: ["builtin.douyin"],
    };

    const result = capture.applyEnrichmentToTabMedia(rawEntries, enrichResp);
    assert.equal(result.applied, true);
    // Excluded ad stream is hidden; mainUrl is reordered first, extraHdUrl second; DRM entry remains intact!
    assert.equal(result.entries.some((e) => e.mediaUrl === adUrl), false);
    assert.equal(result.entries[0].mediaUrl, mainUrl);
    assert.equal(result.entries[1].mediaUrl, extraHdUrl);
    assert.equal(result.entries[0].enrichedFilename, "极客小明 - 海边日落.mp4");
    assert.deepEqual(result.entries[0].enrichedTags, ["douyin", "极客小明"]);
    assert.equal(result.extraSubtitles.length, 1);
    assert.equal(result.extraSubtitles[0].source_kind, "plugin");

    // IMMUTABLE DRM CHECK: DRM entry MUST still be drmProtected=true & isDrmHint=true!
    const drmEntry = result.entries.find((e) => e.mediaUrl === drmUrl);
    assert.ok(drmEntry);
    assert.equal(drmEntry.isDrmHint, true);
    assert.equal(drmEntry.drmProtected, true);
    assert.equal(drmEntry.drm_protected, true);
    const drmMenu = panelModel.buildPanelMenuModel(null, drmEntry);
    assert.equal(drmMenu.drmProtected, true);
    assert.equal(drmMenu.items.length, 0);

    // Floating panel selector & menu model reflect preferred order + enriched filename/tags
    const selector = panelModel.buildStreamSelectorItems(result.entries);
    assert.equal(selector[0].mediaUrl, mainUrl);
    const menu = panelModel.buildPanelMenuModel(null, result.entries[0]);
    assert.equal(menu.suggestedTitle, "极客小明 - 海边日落.mp4");
    assert.deepEqual(menu.enrichedTags, ["douyin", "极客小明"]);

    // offer_download payload carries enriched filename + category/subdirectory/metadata + X-ADM-* headers
    const offerPayload = mediaFilter.buildMediaOfferPayload(result.entries[0], {
      headers: { Referer: "https://www.douyin.com/video/7401" },
      pageUrl: "https://www.douyin.com/video/7401",
    });
    assert.equal(offerPayload.type, "offer_download");
    assert.equal(offerPayload.filename, "极客小明 - 海边日落.mp4");
    assert.equal(offerPayload.category, "Video");
    assert.equal(offerPayload.subdirectory, "Douyin/极客小明");
    assert.deepEqual(offerPayload.metadata, { platform: "douyin", author: "极客小明", video_id: "7401" });
    assert.equal(offerPayload.headers["X-ADM-Category"], "Video");
    assert.equal(offerPayload.headers["X-ADM-Subdirectory"], "Douyin/极客小明");
    assert.equal(JSON.parse(offerPayload.headers["X-ADM-Metadata"]).author, "极客小明");
  });

  it("handles daemon enrichment roundtrip and graceful fallback when daemon is unreachable or times out", async () => {
    const initialEntry = {
      mediaUrl: "https://v26.douyinvod.com/v/clip.mp4",
      mediaKind: "mp4",
      pageUrl: "https://www.douyin.com/video/7488",
      pageTitle: "抖音-记录美好生活",
    };

    // 1. Offline daemon -> graceful fallback, original entry preserved untouched
    const offlineTabMedia = new Map([[7, new Map([[initialEntry.mediaUrl, { ...initialEntry }]])]]);
    const offRes = await captureBridge.enrichCaptureForTab(
      7,
      { pageUrl: initialEntry.pageUrl, pageTitle: initialEntry.pageTitle, fields: { author: "@小明" } },
      { mode: "disconnected", tabMedia: offlineTabMedia, request: async () => { throw new Error("should not call"); } }
    );
    assert.equal(offRes.ok, false);
    assert.equal(offRes.fallback, true);
    assert.equal(offRes.entries[0].pageTitle, "抖音-记录美好生活");

    // 2. Timeout / IPC failure -> graceful fallback without throwing
    const timeoutRes = await captureBridge.enrichCaptureForTab(
      7,
      { pageUrl: initialEntry.pageUrl, pageTitle: initialEntry.pageTitle, fields: { author: "@小明" } },
      { mode: "ws", tabMedia: offlineTabMedia, request: async () => { throw new Error("IPC timeout"); } }
    );
    assert.equal(timeoutRes.ok, false);
    assert.equal(timeoutRes.fallback, true);
    assert.match(timeoutRes.reason, /timeout/i);

    // 3. Connected daemon -> sends enrich_capture, updates tabMedia, broadcasts tab_media_detected & tab_media_enriched
    const tabMedia = new Map([[9, new Map([[initialEntry.mediaUrl, { ...initialEntry }]])]]);
    const sentToTab = [];
    const recordedSubs = [];
    let sentIpc = null;
    const okRes = await captureBridge.enrichCaptureForTab(
      9,
      { pageUrl: initialEntry.pageUrl, pageTitle: initialEntry.pageTitle, fields: { author: "@小明", description: "日落" } },
      {
        mode: "ws",
        tabMedia,
        subtitles: {
          getTabState: () => ({ tracks: [] }),
          recordTabSubtitles: (tid, payload) => recordedSubs.push({ tid, payload }),
        },
        request: async (body) => {
          sentIpc = body;
          return {
            type: "capture_enriched",
            filename: "小明 - 日落.mp4",
            title: "小明 - 日落",
            tags: ["douyin", "小明"],
            metadata: { platform: "douyin", author: "小明" },
            extra_subtitles: [{ url: "https://cdn.douyin.com/s.vtt", language: "zh", label: "中文", format: "vtt" }],
            matched_plugin_ids: ["builtin.douyin"],
          };
        },
      },
      { sendTabMessage: (id, payload) => sentToTab.push({ id, payload }) }
    );

    assert.equal(okRes.ok, true);
    assert.equal(sentIpc.type, "enrich_capture");
    assert.equal(sentIpc.host, "www.douyin.com");
    assert.equal(tabMedia.get(9).get(initialEntry.mediaUrl).enrichedFilename, "小明 - 日落.mp4");
    assert.equal(recordedSubs.length, 1);
    assert.ok(sentToTab.some((m) => m.payload.kind === "tab_media_detected"));
    assert.ok(sentToTab.some((m) => m.payload.kind === "tab_media_enriched"));

    // mergeStoredEnrichment injects tabMedia enrichment into popup_download_media messages cleanly
    const mergedMsg = captureBridge.mergeStoredEnrichment(tabMedia, 9, {
      kind: "popup_download_media",
      mediaUrl: initialEntry.mediaUrl,
      mediaKind: "mp4",
      pageTitle: initialEntry.pageTitle,
    });
    assert.equal(mergedMsg.enrichedFilename, "小明 - 日落.mp4");
    assert.deepEqual(mergedMsg.enrichedMetadata, { platform: "douyin", author: "小明" });
  });

  it("enforces MV3 CSP compliance (zero eval/new Function) and consistent Chromium/Firefox wiring", () => {
    for (const rel of ["media/capture_engine.js", "background/capture_bridge.js", "content/document.js"]) {
      const src = fs.readFileSync(path.join(extDir, rel), "utf8");
      assert.equal(/\beval\s*\(/.test(src), false, `${rel} must never call eval()`);
      assert.equal(/\bnew\s+Function\b/.test(src), false, `${rel} must never call new Function()`);
    }

    const chromeMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.json"), "utf8"));
    const ffMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.firefox.json"), "utf8"));
    const buildSrc = fs.readFileSync(path.join(extDir, "build.mjs"), "utf8");
    const bgSrc = fs.readFileSync(path.join(extDir, "background", "index.js"), "utf8");
    const popupHtml = fs.readFileSync(path.join(extDir, "ui", "popup.html"), "utf8");

    assert.ok(chromeMf.content_scripts[0].js.includes("media/capture_engine.js"));
    assert.ok(ffMf.content_scripts[0].js.includes("media/capture_engine.js"));
    assert.deepEqual(chromeMf.content_scripts[0].js, ffMf.content_scripts[0].js);
    assert.ok(ffMf.background.scripts.includes("media/capture_engine.js"));
    assert.ok(ffMf.background.scripts.includes("background/capture_bridge.js"));
    assert.ok(buildSrc.includes('"media/capture_engine.js"'));
    assert.ok(buildSrc.includes('"background/capture_bridge.js"'));
    assert.ok(bgSrc.includes('"/media/capture_engine.js"'));
    assert.ok(bgSrc.includes('"/background/capture_bridge.js"'));
    assert.ok(popupHtml.includes("media/capture_engine.js"));
  });
});
