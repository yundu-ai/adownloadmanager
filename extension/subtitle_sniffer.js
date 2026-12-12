// Pure-JS multi-platform Subtitle Track sniffer (Generic DOM/Network + YouTube timedtext/tlang + Bilibili wbi/v2).
// Shared across ADM MV3 extension Service Worker, Content Scripts, Shadow Panel, Popup, and Node tests.
(function (root) {
  const SUBTITLE_MIME_MAP = {
    "text/vtt": "vtt",
    "application/x-subrip": "srt",
    "application/ttml+xml": "ttml",
    "text/srt": "srt",
  };

  function classifySubtitleResponse(url, contentType, textHead) {
    const ct = String(contentType || "").split(";")[0].trim().toLowerCase();
    const head = String(textHead || "").trimStart();
    if (SUBTITLE_MIME_MAP[ct]) {
      return { formatHint: SUBTITLE_MIME_MAP[ct] };
    }
    const extMatch = String(url || "").match(/\.(vtt|srt|ass|ssa|ttml|dfxp)(\?|#|$)/i);
    if (extMatch) {
      const ext = extMatch[1].toLowerCase();
      return { formatHint: ext === "dfxp" ? "ttml" : ext };
    }
    if (head.startsWith("WEBVTT")) return { formatHint: "vtt" };
    if (head.startsWith("[Script Info]") || head.includes("\nDialogue:")) return { formatHint: "ass" };
    if (/^<\?xml[^>]*>[\s\S]{0,200}<tt\b|^<tt\b/i.test(head)) return { formatHint: "ttml" };
    return null;
  }

  function resolveAbsoluteUrl(rawUrl, baseUrl) {
    if (!rawUrl) return null;
    const s = String(rawUrl).trim();
    if (!s) return null;
    if (s.startsWith("//")) return "https:" + s;
    try {
      return new URL(s, baseUrl || undefined).toString();
    } catch {
      return /^https?:\/\//i.test(s) ? s : null;
    }
  }

  function extractDomTrackSubtitles(trackDescriptors, pageUrl) {
    const out = [];
    if (!Array.isArray(trackDescriptors)) return out;
    for (let i = 0; i < trackDescriptors.length; i++) {
      const d = trackDescriptors[i];
      if (!d || !d.src) continue;
      const kind = String(d.kind || "subtitles").toLowerCase();
      if (kind !== "subtitles" && kind !== "captions") continue;
      const url = resolveAbsoluteUrl(d.src, pageUrl);
      if (!url) continue;
      const classified = classifySubtitleResponse(url, "", "");
      const lang = String(d.srclang || "und").trim() || "und";
      const label = String(d.label || lang).trim() || lang;
      out.push({
        id: `dom_${i}_${lang}`,
        url,
        language: lang,
        label,
        source_kind: "manual",
        format_hint: classified?.formatHint || "vtt",
        is_default: !!d.default,
        is_translatable: false,
        base_track_id: null,
        target_language: null,
        protocol: "generic",
        headers: {},
      });
    }
    return out;
  }

  function extractTextNode(node) {
    if (!node) return "";
    if (typeof node === "string") return node.trim();
    if (typeof node.simpleText === "string") return node.simpleText.trim();
    if (Array.isArray(node.runs)) {
      return node.runs.map((r) => r?.text || "").join("").trim();
    }
    return "";
  }

  function captureTimedtextContext(url) {
    try {
      const parsed = new URL(url);
      if (!parsed.pathname.includes("/api/timedtext")) return null;
      const pot = parsed.searchParams.get("pot") || "";
      const videoId = parsed.searchParams.get("v") || "";
      const xorb = parsed.searchParams.get("xorb") || "";
      const xobt = parsed.searchParams.get("xobt") || "";
      const xovt = parsed.searchParams.get("xovt") || "";
      return {
        url: parsed.toString(),
        pot: pot || null,
        videoId: videoId || null,
        extraParams: { pot, xorb, xobt, xovt },
      };
    } catch {
      return null;
    }
  }

  function attachTimedtextContext(baseUrl, timedtextContext, targetLang) {
    try {
      const parsed = new URL(baseUrl);
      const baseVid = parsed.searchParams.get("v") || "";
      const ctxVid = timedtextContext?.videoId || "";
      const sameVideo = !baseVid || !ctxVid || baseVid === ctxVid;
      if (sameVideo && timedtextContext?.extraParams) {
        for (const [k, v] of Object.entries(timedtextContext.extraParams)) {
          if (v && !parsed.searchParams.get(k)) {
            parsed.searchParams.set(k, v);
          }
        }
      }
      if (targetLang) {
        parsed.searchParams.set("tlang", targetLang);
      }
      if (!parsed.searchParams.get("fmt")) {
        parsed.searchParams.set("fmt", "json3");
      }
      return parsed.toString();
    } catch {
      return baseUrl;
    }
  }

  function buildYouTubeTranslatedTrack(baseTrack, targetLang, targetLabel, timedtextContext) {
    const lang = String(targetLang || "").trim();
    const url = attachTimedtextContext(baseTrack.url, timedtextContext, lang);
    const labelText = targetLabel ? `${targetLabel} (${lang})` : lang;
    return {
      id: `yt_tlang_${baseTrack.language || "src"}_${lang}`,
      url,
      language: lang,
      label: labelText,
      source_kind: "auto_translated",
      format_hint: "json3",
      is_default: false,
      is_translatable: false,
      base_track_id: baseTrack.id || null,
      target_language: lang,
      protocol: "youtube_timedtext",
      headers: baseTrack.headers ? { ...baseTrack.headers } : {},
    };
  }

  function resolveJsonValueByPath(obj, dotPath) {
    if (!obj || !dotPath) return undefined;
    let cur = obj;
    for (const seg of String(dotPath).split(".").filter(Boolean)) {
      if (cur == null || typeof cur !== "object" || !(seg in cur)) return undefined;
      cur = cur[seg];
    }
    return cur;
  }

  function extractYouTubeTracks(parsedObj, timedtextContext, jsonPaths) {
    let renderer = null;
    for (const p of Array.isArray(jsonPaths) ? jsonPaths : []) {
      const candidate = resolveJsonValueByPath(parsedObj, p);
      if (candidate && typeof candidate === "object") {
        renderer = candidate;
        break;
      }
    }
    if (!renderer) {
      renderer =
        parsedObj?.captions?.playerCaptionsTracklistRenderer ||
        parsedObj?.playerCaptionsTracklistRenderer ||
        null;
    }
    if (!renderer) {
      return { tracks: [], translationLanguages: [], protocol: "youtube_timedtext" };
    }
    const rawTracks = Array.isArray(renderer.captionTracks) ? renderer.captionTracks : [];
    const tracks = [];
    for (let i = 0; i < rawTracks.length; i++) {
      const item = rawTracks[i];
      if (!item?.baseUrl) continue;
      const isAsr = String(item.kind || "").toLowerCase() === "asr";
      const lang = String(item.languageCode || "und").trim();
      const label = extractTextNode(item.name) || lang;
      const url = attachTimedtextContext(item.baseUrl, timedtextContext, null);
      tracks.push({
        id: `yt_${item.vssId || i}_${lang}`,
        url,
        language: lang,
        label,
        source_kind: isAsr ? "auto_generated" : "manual",
        format_hint: "json3",
        is_default: i === 0,
        is_translatable: item.isTranslatable !== false,
        base_track_id: null,
        target_language: null,
        protocol: "youtube_timedtext",
        headers: {},
      });
    }

    const rawLangs = Array.isArray(renderer.translationLanguages)
      ? renderer.translationLanguages
      : [];
    const translationLanguages = rawLangs
      .map((l) => ({
        code: String(l?.languageCode || "").trim(),
        name: extractTextNode(l?.languageName) || String(l?.languageCode || "").trim(),
      }))
      .filter((l) => l.code);

    return { tracks, translationLanguages, protocol: "youtube_timedtext" };
  }

  function extractBilibiliTracks(parsedObj, responseUrl, jsonPaths) {
    const data = parsedObj?.data || parsedObj;
    let list = null;
    for (const p of Array.isArray(jsonPaths) ? jsonPaths : []) {
      const candidate = resolveJsonValueByPath(parsedObj, p);
      if (Array.isArray(candidate)) {
        list = candidate;
        break;
      }
    }
    if (!list) list = data?.subtitle?.subtitles;
    if (!Array.isArray(list)) {
      return { tracks: [], translationLanguages: [], protocol: "bilibili_bcc", cid: null };
    }
    let cid = data?.cid != null ? String(data.cid) : null;
    if (!cid && responseUrl) {
      try {
        cid = new URL(responseUrl).searchParams.get("cid");
      } catch {}
    }
    const tracks = [];
    for (let i = 0; i < list.length; i++) {
      const item = list[i];
      const url = resolveAbsoluteUrl(item?.subtitle_url, "https://www.bilibili.com");
      if (!url) continue;
      const rawLang = String(item.lan || "zh-CN").trim();
      const isAi = rawLang.startsWith("ai-") || Number(item.ai_type || 0) > 0;
      const cleanLang = rawLang.replace(/^ai-/, "") || "zh-CN";
      const label = String(item.lan_doc || rawLang).trim();
      tracks.push({
        id: `bili_${cid || "0"}_${item.id || i}_${rawLang}`,
        url,
        language: cleanLang,
        label,
        source_kind: isAi ? "auto_generated" : "manual",
        format_hint: "bcc",
        is_default: i === 0,
        is_translatable: false,
        base_track_id: null,
        target_language: null,
        protocol: "bilibili_bcc",
        cid,
        headers: { Referer: "https://www.bilibili.com/" },
      });
    }
    return { tracks, translationLanguages: [], protocol: "bilibili_bcc", cid };
  }

  function resolveJsonStringPaths(obj, segments, idx, out) {
    if (obj == null) return;
    if (idx >= segments.length) {
      if (typeof obj === "string" && /^(https?:)?\/\//i.test(obj.trim())) {
        out.push(obj.trim());
      }
      return;
    }
    const seg = segments[idx];
    if (seg === "*") {
      if (Array.isArray(obj)) {
        for (const item of obj) resolveJsonStringPaths(item, segments, idx + 1, out);
      } else if (typeof obj === "object") {
        for (const val of Object.values(obj)) resolveJsonStringPaths(val, segments, idx + 1, out);
      }
    } else if (typeof obj === "object" && seg in obj) {
      resolveJsonStringPaths(obj[seg], segments, idx + 1, out);
    }
  }

  function extractSubtitlesFromSiteRule(rule, responseUrl, responseText, context) {
    if (!rule || rule.enabled === false || !responseText) {
      return { tracks: [], translationLanguages: [], protocol: "generic", cid: null };
    }
    const urlPats = rule.subtitle_url_patterns || [];
    if (urlPats.length > 0 && responseUrl) {
      const matched = urlPats.some((p) => {
        try {
          return new RegExp(p, "i").test(responseUrl);
        } catch {
          return String(responseUrl).toLowerCase().includes(String(p).toLowerCase());
        }
      });
      if (!matched) {
        return { tracks: [], translationLanguages: [], protocol: "generic", cid: null };
      }
    }

    const protocol = String(rule.subtitle_protocol || "generic").toLowerCase();
    let parsedObj = null;
    if (typeof responseText === "string") {
      try {
        parsedObj = JSON.parse(responseText);
      } catch {}
    } else if (typeof responseText === "object") {
      parsedObj = responseText;
    }

    if (protocol === "youtube_timedtext" && parsedObj) {
      return extractYouTubeTracks(
        parsedObj,
        context?.timedtextContext || null,
        rule.subtitle_json_paths
      );
    }
    if (protocol === "bilibili_bcc" && parsedObj) {
      return extractBilibiliTracks(parsedObj, responseUrl, rule.subtitle_json_paths);
    }

    const foundUrls = [];
    if (parsedObj) {
      for (const p of rule.subtitle_json_paths || []) {
        const segs = String(p).split(".").filter(Boolean);
        resolveJsonStringPaths(parsedObj, segs, 0, foundUrls);
      }
    }
    if (typeof responseText === "string") {
      for (const pat of rule.subtitle_regexes || []) {
        try {
          const re = new RegExp(pat, "gi");
          let m;
          while ((m = re.exec(responseText)) !== null) {
            const u = (m[1] || m[0] || "").trim();
            if (/^https?:\/\//i.test(u)) foundUrls.push(u);
            if (foundUrls.length >= 64) break;
          }
        } catch {}
      }
    }

    const seen = new Set();
    const tracks = [];
    for (let i = 0; i < foundUrls.length; i++) {
      const url = resolveAbsoluteUrl(foundUrls[i], responseUrl);
      if (!url || seen.has(url)) continue;
      seen.add(url);
      const classified = classifySubtitleResponse(url, "", "");
      tracks.push({
        id: `rule_${rule.id || "sub"}_${i}`,
        url,
        language: "und",
        label: `Subtitle ${i + 1}`,
        source_kind: "generic",
        format_hint: classified?.formatHint || "vtt",
        is_default: i === 0,
        is_translatable: false,
        base_track_id: null,
        target_language: null,
        protocol: "generic",
        headers: {},
      });
    }
    return { tracks, translationLanguages: [], protocol: "generic", cid: null };
  }

  function mergeAndDeduplicateSubtitles(existing, incoming, options) {
    const opts = options || {};
    const kept = (Array.isArray(existing) ? existing : []).filter((t) => {
      if (!t || !t.url) return false;
      if (opts.replaceProtocol && t.protocol === opts.replaceProtocol) {
        if (!opts.replaceCid || !t.cid || String(t.cid) !== String(opts.replaceCid)) {
          return false;
        }
      }
      return true;
    });
    const byKey = new Map();
    for (const t of kept) {
      byKey.set(`${t.protocol || "generic"}::${t.url}`, t);
    }
    for (const t of Array.isArray(incoming) ? incoming : []) {
      if (!t || !t.url) continue;
      const key = `${t.protocol || "generic"}::${t.url}`;
      const prev = byKey.get(key);
      byKey.set(key, prev ? { ...prev, ...t } : t);
    }
    return Array.from(byKey.values());
  }

  function mapManifestProbeSubtitles(probeResult) {
    if (!probeResult || !Array.isArray(probeResult.subtitle_tracks)) return [];
    const baseUrl = probeResult.manifest_url || "";
    return probeResult.subtitle_tracks.map((st, idx) => {
      const subId = st.id || String(idx);
      const trackUrl = st.url || (baseUrl ? `${baseUrl}#adm_sub=${encodeURIComponent(subId)}` : "");
      return {
        id: `manifest_${subId}`,
        url: trackUrl,
        language: st.language || "und",
        label: st.label || st.language || `Manifest Subtitle ${idx + 1}`,
        source_kind: "manifest",
        format_hint: "vtt",
        is_default: !!st.is_default,
        is_translatable: false,
        base_track_id: null,
        target_language: null,
        protocol: "generic",
        manifest_subtitle_id: st.id || null,
        headers: {},
      };
    });
  }

  const api = {
    classifySubtitleResponse,
    extractDomTrackSubtitles,
    captureTimedtextContext,
    attachTimedtextContext,
    buildYouTubeTranslatedTrack,
    extractYouTubeTracks,
    extractBilibiliTracks,
    extractSubtitlesFromSiteRule,
    mergeAndDeduplicateSubtitles,
    mapManifestProbeSubtitles,
  };

  root.AdmSubtitles = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : self);
