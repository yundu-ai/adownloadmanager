// Pure declarative Capture Rule engine shared across SW, Content Scripts, Popup, and Node tests.
// Strictly MV3 CSP compliant: declarative rule interpretation only (no dynamic code execution).
(function (root) {
  const FORBIDDEN = new Set(["__proto__", "prototype", "constructor"]);
  const SEMANTIC_PATHS = {
    author: ["authorInfo.nickname", "author.nickname", "aweme_detail.author.nickname", "videoDetail.authorInfo.nickname", "app.videoDetail.authorInfo.nickname", "nickname", "author"],
    description: ["aweme_detail.desc", "videoDetail.desc", "app.videoDetail.desc", "desc", "description", "title"],
    video_id: ["aweme_detail.aweme_id", "videoDetail.awemeId", "app.videoDetail.awemeId", "aweme_id", "awemeId", "video_id", "videoId"],
  };
  const hasOwn = (o, k) => Boolean(o && typeof o === "object" && Object.prototype.hasOwnProperty.call(o, k));
  const trimOrNull = (s) => (typeof s === "string" && s.trim() ? s.trim() : null);

  function matchesDomain(host, pattern) {
    const api = root.AdmRules || (typeof require === "function" ? (() => { try { return require("./rules_engine.js"); } catch { return null; } })() : null);
    if (api?.matchesDomainPattern) return api.matchesDomainPattern(host, pattern);
    const h = String(host || "").trim().replace(/\.$/, "").toLowerCase();
    const p = String(pattern || "").trim().replace(/\.$/, "").toLowerCase();
    if (!h || !p) return false;
    if (p === "*") return true;
    if (p.startsWith("*.")) { const s = p.slice(2); return Boolean(s && h.length > s.length && h.endsWith("." + s)); }
    return h === p;
  }

  function hostPatternSpecificity(host, patterns) {
    let best = 0;
    for (const raw of Array.isArray(patterns) ? patterns : []) {
      const p = String(raw || "").trim().replace(/\.$/, "").toLowerCase();
      if (p && matchesDomain(host, p)) best = Math.max(best, p === "*" ? 1 : p.startsWith("*.") ? 2 : 3);
    }
    return best;
  }

  function liftLegacySiteRule(rule) {
    if (!rule || typeof rule !== "object") return null;
    const id = String(rule.id || "").trim(), arr = (v) => (Array.isArray(v) ? v : []);
    return {
      id, plugin_id: rule.plugin_id || (id ? `legacy.site_rule.${id}` : "legacy.site_rule"),
      name: rule.name || id || "Legacy Site Rule", enabled: rule.enabled !== false,
      priority: typeof rule.priority === "number" ? rule.priority : -500, host_patterns: arr(rule.host_patterns),
      title_selector: rule.title_selector || null, active_media_scope: rule.active_media_scope || null,
      fields: rule.fields && typeof rule.fields === "object" ? rule.fields : {},
      response_url_patterns: arr(rule.response_url_patterns), media_json_paths: arr(rule.media_json_paths),
      media_regexes: arr(rule.media_regexes), subtitle_url_patterns: arr(rule.subtitle_url_patterns),
      subtitle_json_paths: arr(rule.subtitle_json_paths), subtitle_regexes: arr(rule.subtitle_regexes),
      subtitle_protocol: rule.subtitle_protocol || "generic", supports_enrich_hook: Boolean(rule.supports_enrich_hook),
    };
  }
  function matchCaptureRulesForHost(host, captureRules, legacySiteRules) {
    const byId = new Map();
    const items = [
      ...(Array.isArray(captureRules) ? captureRules.map((rule) => ({ rule, legacy: false })) : []),
      ...(Array.isArray(legacySiteRules) ? legacySiteRules.map((r) => ({ rule: liftLegacySiteRule(r), legacy: true })) : []),
    ];
    let seq = 0;
    for (const item of items) {
      const rule = item.rule;
      if (!rule || rule.enabled === false) continue;
      const spec = hostPatternSpecificity(host, rule.host_patterns);
      if (spec <= 0) continue;
      const prio = typeof rule.priority === "number" ? rule.priority : item.legacy ? -500 : 0;
      const id = rule.id ? String(rule.id) : `__anon_${seq++}`;
      const prev = byId.get(id);
      if (!prev || prio > prev.prio || (prio === prev.prio && prev.legacy && !item.legacy)) {
        byId.set(id, { rule, prio, spec, legacy: item.legacy, id });
      }
    }
    return Array.from(byId.values()).sort((a, b) => b.prio - a.prio || b.spec - a.spec || a.id.localeCompare(b.id)).map((x) => x.rule);
  }
  function queryAll(node, sel) {
    if (!node || !sel) return [];
    try {
      if (typeof node.querySelectorAll === "function") return Array.from(node.querySelectorAll(sel) || []);
      if (typeof node.querySelector === "function") { const h = node.querySelector(sel); return h ? [h] : []; }
    } catch {}
    return [];
  }
  function queryOne(node, sel) {
    if (!node || !sel) return null;
    try {
      if (typeof node.matches === "function" && node.matches(sel)) return node;
      if (typeof node.querySelector === "function") return node.querySelector(sel);
      if (typeof node.querySelectorAll === "function") return node.querySelectorAll(sel)?.[0] || null;
    } catch {}
    return null;
  }
  function nodeContains(container, target) {
    if (!container || !target) return false;
    if (container === target) return true;
    try { if (typeof container.contains === "function") return Boolean(container.contains(target)); } catch {}
    for (let c = target.parentElement || target.parentNode, d = 0; c && d < 32; d++, c = c.parentElement || c.parentNode) if (c === container) return true;
    return false;
  }
  function findClosest(el, selectors, doc) {
    for (const sel of Array.isArray(selectors) ? selectors : []) {
      if (!sel) continue;
      try { if (typeof el.closest === "function") { const hit = el.closest(sel); if (hit) return hit; } } catch {}
      for (let c = el, d = 0; c && d < 32; d++, c = c.parentElement || c.parentNode) { try { if (typeof c.matches === "function" && c.matches(sel)) return c; } catch {} }
      for (const cand of queryAll(doc, sel)) if (nodeContains(cand, el)) return cand;
    }
    return null;
  }
  function visibleArea(el, vp) {
    if (!el || typeof el.getBoundingClientRect !== "function") return { inVp: true, area: 1 };
    const r = el.getBoundingClientRect();
    if (!r || r.width <= 0 || r.height <= 0) return { inVp: false, area: 0 };
    const area = Math.max(0, Math.min(r.right, vp.w) - Math.max(r.left, 0)) * Math.max(0, Math.min(r.bottom, vp.h) - Math.max(r.top, 0));
    return { inVp: area > 0, area };
  }

  function findActiveMediaContext(doc, scopeConfig) {
    if (!doc) return { activeMedia: null, container: null, modalContainer: null, document: null, activeMediaUrl: "" };
    const cfg = scopeConfig && typeof scopeConfig === "object" ? scopeConfig : {};
    const containerSels = Array.isArray(cfg.container_selectors) ? cfg.container_selectors : [];
    const modalSels = Array.isArray(cfg.modal_selectors) ? cfg.modal_selectors : [];
    const preferPlaying = cfg.prefer_playing_video !== false;
    const vp = {
      w: Number(doc.defaultView?.innerWidth || (typeof window !== "undefined" ? window.innerWidth : 1920)) || 1920,
      h: Number(doc.defaultView?.innerHeight || (typeof window !== "undefined" ? window.innerHeight : 1080)) || 1080,
    };
    let modalContainer = null;
    for (const sel of modalSels) {
      const hits = queryAll(doc, sel);
      const vis = hits.find((n) => !n.hidden && n.style?.display !== "none" && visibleArea(n, vp).area > 0) || hits[0];
      if (vis) { modalContainer = vis; break; }
    }
    let best = null;
    let bestScore = null;
    for (const el of queryAll(doc, "video, audio")) {
      const vis = visibleArea(el, vp);
      const playing = el.paused === false && el.ended !== true && (el.readyState == null || el.readyState > 0);
      const inModal = Boolean(modalContainer && nodeContains(modalContainer, el));
      const matched = findClosest(el, containerSels, doc);
      const score = [preferPlaying && playing ? 1 : 0, inModal ? 1 : 0, vis.inVp ? 1 : 0, vis.area, matched ? 1 : 0, String(el.tagName || "").toLowerCase() === "video" ? 1 : 0];
      let better = !bestScore;
      for (let i = 0; !better && i < score.length; i++) {
        if (score[i] !== bestScore[i]) { better = score[i] > bestScore[i]; break; }
      }
      if (better) { best = { el, matched, inModal }; bestScore = score; }
    }
    const activeMedia = best?.el || null;
    let container = best?.matched || (best?.inModal ? modalContainer : null) || activeMedia?.parentElement || null;
    if (!container) {
      for (const sel of containerSels) { const h = queryOne(doc, sel); if (h) { container = h; break; } }
      if (!container && modalContainer) container = modalContainer;
    }
    const activeMediaUrl = String(activeMedia?.currentSrc || activeMedia?.src || activeMedia?.getAttribute?.("src") || "").trim();
    return { activeMedia, container, modalContainer, document: doc, activeMediaUrl };
  }

  function splitPath(p) {
    return String(p || "").replace(/\[(\d+|\*)\]/g, ".$1").split(".").map((s) => s.trim()).filter(Boolean);
  }

  function readPathValues(obj, segs, idx, out) {
    if (obj == null) return;
    if (idx >= segs.length) { out.push(obj); return; }
    const seg = segs[idx];
    if (FORBIDDEN.has(seg)) return;
    if (seg === "*") {
      for (const v of Array.isArray(obj) ? obj : typeof obj === "object" ? Object.values(obj) : []) readPathValues(v, segs, idx + 1, out);
    } else if (Array.isArray(obj) && /^\d+$/.test(seg)) {
      const n = Number(seg); if (n >= 0 && n < obj.length) readPathValues(obj[n], segs, idx + 1, out);
    } else if (hasOwn(obj, seg)) {
      readPathValues(obj[seg], segs, idx + 1, out);
    }
  }

  function cleanScalar(v) {
    return typeof v === "string" ? v.trim() || null : typeof v === "number" && Number.isFinite(v) ? String(v) : null;
  }

  function readFirstScalar(obj, pathStr) {
    const segs = splitPath(pathStr);
    if (!segs.length) return cleanScalar(obj);
    const out = [];
    readPathValues(obj, segs, 0, out);
    for (const v of out) { const s = cleanScalar(v); if (s) return s; }
    return null;
  }

  function searchSemantic(obj, fieldName, depth = 0) {
    if (!obj || typeof obj !== "object" || depth > 5) return null;
    for (const p of SEMANTIC_PATHS[fieldName] || [fieldName]) { const h = readFirstScalar(obj, p); if (h) return h; }
    for (const v of Array.isArray(obj) ? obj : Object.values(obj)) {
      if (v && typeof v === "object") { const n = searchSemantic(v, fieldName, depth + 1); if (n) return n; }
    }
    return null;
  }

  function matchUrlPat(url, pat) {
    const u = String(url || ""), p = String(pat || "");
    if (!u || !p) return false;
    try { return new RegExp(p, "i").test(u); } catch { return u.toLowerCase().includes(p.toLowerCase()); }
  }

  function readDomValue(rootNode, selectors, attribute) {
    if (!rootNode) return null;
    for (const sel of Array.isArray(selectors) ? selectors : []) {
      const el = queryOne(rootNode, sel);
      if (!el) continue;
      let val = attribute ? el.getAttribute?.(attribute) || "" : el.textContent || el.getAttribute?.("content") || "";
      if (attribute && !val) {
        const m = String(sel).match(/^\[\s*([a-zA-Z0-9_-]+)\s*\]$/);
        if (m && m[1] !== attribute) val = el.getAttribute?.(m[1]) || "";
      }
      if (String(val || "").trim()) return String(val).trim();
    }
    return null;
  }

  function matchResponseByKey(json, keyPath, valPath, expectedKey) {
    const topKey = readFirstScalar(json, keyPath);
    if (topKey != null) return topKey === expectedKey ? readFirstScalar(json, valPath) : null;
    const keySegs = splitPath(keyPath), valSegs = splitPath(valPath);
    const keyLeaf = keySegs[keySegs.length - 1], relVal = valSegs.length > 1 ? valSegs.slice(1).join(".") : valPath;
    const queue = [json];
    for (let seen = 0; queue.length && seen < 256; seen++) {
      const cur = queue.shift();
      if (!cur || typeof cur !== "object") continue;
      if (Array.isArray(cur)) {
        for (const item of cur) {
          if (!item || typeof item !== "object") continue;
          if (readFirstScalar(item, keyLeaf) === expectedKey) {
            const hit = readFirstScalar(item, relVal) || readFirstScalar(item, valPath);
            if (hit) return hit;
          }
          queue.push(item);
        }
      } else {
        for (const child of Object.values(cur)) if (child && typeof child === "object") queue.push(child);
      }
    }
    return null;
  }

  function extractSource(src, fieldName, ctx, activeCtx, rawSnapshots, keyHint) {
    if (!src || typeof src !== "object") return null;
    if (src.kind === "dom") {
      const scope = src.scope || "active_media";
      if (scope === "modal") return readDomValue(activeCtx.modalContainer, src.selectors, src.attribute);
      if (scope === "document") return readDomValue(activeCtx.document, src.selectors, src.attribute);
      if (activeCtx.container) return readDomValue(activeCtx.container, src.selectors, src.attribute);
      return readDomValue(activeCtx.modalContainer, src.selectors, src.attribute) || readDomValue(activeCtx.document, src.selectors, src.attribute);
    }
    if (src.kind === "global") {
      const segs = splitPath(src.path);
      if (!segs.length || FORBIDDEN.has(segs[0])) return null;
      const rootKey = segs[0];
      let cur = hasOwn(ctx.globals, rootKey) ? ctx.globals[rootKey] : undefined;
      if (cur === undefined && ctx.document?.getElementById) { try { cur = ctx.document.getElementById(rootKey)?.textContent; } catch {} }
      if (cur == null) return null;
      if (typeof cur === "string" && src.url_decode) { try { cur = decodeURIComponent(cur); } catch {} }
      if (typeof cur === "string" && src.parse_json) { try { cur = JSON.parse(cur); } catch {} }
      if (rawSnapshots && !hasOwn(rawSnapshots, rootKey)) rawSnapshots[rootKey] = typeof cur === "string" ? cur.slice(0, 65536) : cur;
      if (segs.length > 1) { const out = []; readPathValues(cur, segs.slice(1), 0, out); cur = out[0]; }
      if (src.json_path && cur && typeof cur === "object") { const hit = readFirstScalar(cur, src.json_path); if (hit) return hit; }
      return cleanScalar(cur) || (cur && typeof cur === "object" ? searchSemantic(cur, fieldName) : null);
    }
    if (src.kind === "response_json") {
      const pats = Array.isArray(src.url_patterns) ? src.url_patterns : [];
      const parsedList = [];
      for (let i = (ctx.responses || []).length - 1; i >= 0; i--) {
        const r = ctx.responses[i];
        if (!r || (pats.length && !pats.some((p) => matchUrlPat(r.url, p)))) continue;
        let parsed = r.json;
        if (parsed === undefined && typeof r.text === "string") { try { parsed = JSON.parse(r.text); } catch { continue; } }
        if (parsed && typeof parsed === "object") parsedList.push(parsed);
      }
      if (!parsedList.length) return null;
      if (src.match_key_path && keyHint) {
        for (const p of parsedList) { const hit = matchResponseByKey(p, src.match_key_path, src.json_path || "", String(keyHint)); if (hit) return hit; }
        return null;
      }
      for (const p of parsedList) { const hit = readFirstScalar(p, src.json_path || ""); if (hit) return hit; }
      return null;
    }
    if (src.kind === "url_param") {
      if (!src.param || !ctx.pageUrl) return null;
      try { return new URL(ctx.pageUrl).searchParams.get(src.param)?.trim() || null; } catch { return null; }
    }
    if (src.kind === "url_regex") {
      if (!src.regex || !ctx.pageUrl) return null;
      try {
        const m = new RegExp(src.regex).exec(ctx.pageUrl);
        return m ? String(m[typeof src.group === "number" ? src.group : 1] ?? m[0] ?? "").trim() || null : null;
      } catch { return null; }
    }
    if (src.kind === "meta") {
      const sels = Array.isArray(src.selectors) && src.selectors.length ? src.selectors : ["meta"];
      return readDomValue(activeCtx.document, sels, src.attribute || "content");
    }
    return null;
  }

  function collectFieldsForRule(rule, rawCtx) {
    const ctx = rawCtx && typeof rawCtx === "object" ? rawCtx : {};
    const pageUrl = ctx.pageUrl || ctx.document?.location?.href || "";
    const normCtx = { ...ctx, pageUrl };
    const activeContext = ctx.activeContext || findActiveMediaContext(ctx.document, rule?.active_media_scope);
    const specs = rule?.fields && typeof rule.fields === "object" ? rule.fields : {};
    const rawSnapshots = {}, fields = {};
    let keyHint = ctx.videoIdHint || "";
    const keys = Object.keys(specs);
    const runField = (k) => {
      fields[k] = null;
      for (const s of Array.isArray(specs[k]) ? specs[k] : []) {
        const v = extractSource(s, k, normCtx, activeContext, rawSnapshots, keyHint);
        if (v) { fields[k] = v; return v; }
      }
      return null;
    };
    if (keys.includes("video_id")) { const vid = runField("video_id"); if (vid && !keyHint) keyHint = vid; }
    if (!keyHint && pageUrl) { const m = pageUrl.match(/[?&]modal_id=(\d+)|\/(?:video|note)\/(\d+)/); if (m) keyHint = m[1] || m[2] || ""; }
    for (const k of keys) if (k !== "video_id") runField(k);
    return { fields, rawSnapshots, activeContext };
  }

  function collectFieldsForRules(rules, ctx) {
    const fields = {}, rawSnapshots = {};
    let activeContext = null;
    for (const rule of Array.isArray(rules) ? rules : []) {
      const res = collectFieldsForRule(rule, ctx);
      if (!activeContext && res.activeContext) activeContext = res.activeContext;
      for (const [k, v] of Object.entries(res.fields)) if (fields[k] == null && v != null || !hasOwn(fields, k)) fields[k] = v;
      for (const [k, v] of Object.entries(res.rawSnapshots)) if (!hasOwn(rawSnapshots, k)) rawSnapshots[k] = v;
    }
    return { fields, rawSnapshots, activeContext };
  }

  function buildEnrichRequest({ pageUrl, host, pageTitle, fields, rawSnapshots, media, subtitles } = {}) {
    const cleanUrl = String(pageUrl || "");
    let cleanHost = String(host || "").trim().toLowerCase();
    if (!cleanHost && cleanUrl) { try { cleanHost = new URL(cleanUrl).hostname.toLowerCase(); } catch {} }
    const normFields = {};
    for (const [k, v] of Object.entries(fields && typeof fields === "object" ? fields : {})) {
      normFields[k] = v == null || String(v).trim() === "" ? null : String(v).trim();
    }
    return {
      page_url: cleanUrl, host: cleanHost, page_title: pageTitle ? String(pageTitle) : null,
      fields: normFields, raw_snapshots: rawSnapshots && typeof rawSnapshots === "object" ? rawSnapshots : {},
      media: (Array.isArray(media) ? media : []).filter((m) => m && (m.url || m.mediaUrl)).map((m) => ({
        url: String(m.url || m.mediaUrl), kind: m.kind || m.mediaKind || null, mime: m.mime || null,
        label: m.label || null, filename: m.filename || m.enrichedFilename || null,
        drm_protected: Boolean(m.drm_protected || m.drmProtected || m.isDrmHint),
      })),
      subtitles: (Array.isArray(subtitles) ? subtitles : []).filter((s) => s && s.url).map((s) => ({
        url: String(s.url), language: s.language || null, label: s.label || null, format: s.format || s.format_hint || null,
      })),
    };
  }

  const isDrm = (e) => Boolean(e && (e.isDrmHint || e.drmProtected || e.drm_protected));

  function applyEnrichmentToTabMedia(entriesInput, resp) {
    const knownDrm = new Set();
    const base = Array.from(entriesInput || []).filter((e) => e && (e.mediaUrl || e.url)).map((e) => {
      const url = e.mediaUrl || e.url, drm = isDrm(e);
      if (drm) knownDrm.add(url);
      return { ...e, mediaUrl: url, mediaKind: e.mediaKind || e.kind || "mp4", isDrmHint: drm, drmProtected: drm, drm_protected: drm };
    });
    if (!resp || typeof resp !== "object") return { entries: base, extraSubtitles: [], applied: false };
    const excludeSet = new Set((Array.isArray(resp.exclude_media_urls) ? resp.exclude_media_urls : []).map((u) => String(u || "").trim()).filter(Boolean));
    const prefIdx = new Map((Array.isArray(resp.preferred_media_urls) ? resp.preferred_media_urls : []).map((u) => String(u || "").trim()).filter(Boolean).map((u, i) => [u, i]));
    const filename = trimOrNull(resp.filename), title = trimOrNull(resp.title), category = trimOrNull(resp.category), subdirectory = trimOrNull(resp.subdirectory);
    const tags = Array.from(new Set((Array.isArray(resp.tags) ? resp.tags : []).map((t) => String(t || "").trim()).filter(Boolean)));
    const metadata = resp.metadata && typeof resp.metadata === "object" ? { ...resp.metadata } : {};
    const matchedPluginIds = Array.isArray(resp.matched_plugin_ids) ? [...resp.matched_plugin_ids] : [];
    const byUrl = new Map();
    for (const e of base) if (!excludeSet.has(e.mediaUrl) || e.drmProtected) byUrl.set(e.mediaUrl, e);
    for (const ex of Array.isArray(resp.extra_media) ? resp.extra_media : []) {
      const url = String(ex?.url || "").trim();
      if (!/^https?:\/\//i.test(url) || (excludeSet.has(url) && !knownDrm.has(url))) continue;
      const cur = byUrl.get(url);
      // Immutable DRM guarantee: plugins can never clear or downgrade an existing DRM flag.
      const drm = Boolean(knownDrm.has(url) || cur?.drmProtected || ex.drm_protected);
      if (cur) {
        cur.isDrmHint = cur.drmProtected = cur.drm_protected = drm;
        if (!cur.label && ex.label) cur.label = ex.label;
        if (!cur.mime && ex.mime) cur.mime = ex.mime;
      } else {
        byUrl.set(url, {
          mediaUrl: url, mediaKind: ex.kind || "mp4", mime: ex.mime || null, label: ex.label || null, filename: ex.filename || null,
          pageUrl: base[0]?.pageUrl || "", pageTitle: base[0]?.pageTitle || "",
          isDrmHint: drm, drmProtected: drm, drm_protected: drm, isLive: false, sizeBytes: null, detectedAt: Date.now(),
        });
      }
    }
    const entries = Array.from(byUrl.values()).map((e) => {
      const drm = Boolean(knownDrm.has(e.mediaUrl) || isDrm(e));
      const stem = filename ? filename.replace(/\.[a-z0-9]{2,5}$/i, "").trim() : null;
      return {
        ...e, rawPageTitle: e.rawPageTitle || e.pageTitle || "", pageTitle: title || stem || e.pageTitle || "",
        filename: filename || e.filename || null, enrichedFilename: filename || e.enrichedFilename || null,
        enrichedTitle: title || e.enrichedTitle || null, enrichedCategory: category || e.enrichedCategory || null,
        enrichedSubdirectory: subdirectory || e.enrichedSubdirectory || null,
        enrichedTags: tags.length ? tags : Array.from(new Set(e.enrichedTags || [])),
        enrichedMetadata: { ...(e.enrichedMetadata || {}), ...metadata },
        matchedPluginIds: matchedPluginIds.length ? matchedPluginIds : e.matchedPluginIds || [],
        preferredRank: prefIdx.has(e.mediaUrl) ? prefIdx.get(e.mediaUrl) : null,
        isDrmHint: drm, drmProtected: drm, drm_protected: drm,
      };
    });
    entries.sort((a, b) => (a.preferredRank ?? Number.MAX_SAFE_INTEGER) - (b.preferredRank ?? Number.MAX_SAFE_INTEGER));
    const extraSubtitles = (Array.isArray(resp.extra_subtitles) ? resp.extra_subtitles : [])
      .filter((s) => s && /^https?:\/\//i.test(String(s.url || "")))
      .map((s, i) => ({
        id: `plugin_sub_${i}_${String(s.url).slice(-24)}`, url: String(s.url), language: s.language || "und",
        label: s.label || `Subtitle (${String(s.format || "vtt").toUpperCase()})`, format_hint: s.format || "vtt",
        source_kind: "plugin", protocol: "generic", is_default: false, is_translatable: false, base_track_id: null, target_language: null,
      }));
    return { entries, extraSubtitles, applied: true, enrichment: { filename, title, category, subdirectory, tags, metadata, matchedPluginIds } };
  }

  function applyEnrichmentToOfferPayload(payload, src) {
    if (!payload || !src || typeof src !== "object") return payload;
    const next = { ...payload, headers: { ...(payload.headers || {}) } };
    const filename = trimOrNull(src.enrichedFilename || src.filename);
    if (filename) next.filename = filename;
    const category = trimOrNull(src.enrichedCategory || src.category);
    if (category) { next.category = category; next.headers["X-ADM-Category"] = category; }
    const subdirectory = trimOrNull(src.enrichedSubdirectory || src.subdirectory);
    if (subdirectory) { next.subdirectory = subdirectory; next.headers["X-ADM-Subdirectory"] = subdirectory; }
    const metadata = src.enrichedMetadata || src.metadata;
    if (metadata && typeof metadata === "object" && Object.keys(metadata).length > 0) {
      next.metadata = { ...metadata }; next.headers["X-ADM-Metadata"] = JSON.stringify(next.metadata);
    }
    return next;
  }

  function createPageCaptureBuffer(maxResponses = 16) {
    const globals = {}, responses = [];
    return {
      globals, responses,
      mergeGlobals(snap) { if (snap && typeof snap === "object") for (const [k, v] of Object.entries(snap)) if (!FORBIDDEN.has(k) && v !== undefined) globals[k] = v; },
      recordResponse(url, text) { if (!url || !text) return; responses.push({ url: String(url), text: String(text).slice(0, 200_000) }); if (responses.length > maxResponses) responses.splice(0, responses.length - maxResponses); },
      reset() { for (const k of Object.keys(globals)) delete globals[k]; responses.length = 0; },
    };
  }

  const api = {
    liftLegacySiteRule, hostPatternSpecificity, matchCaptureRulesForHost, findActiveMediaContext,
    collectFieldsForRule, collectFieldsForRules, buildEnrichRequest,
    applyEnrichmentToTabMedia, applyEnrichmentToOfferPayload, createPageCaptureBuffer,
  };
  root.AdmCapture = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof globalThis !== "undefined" ? globalThis : self);
