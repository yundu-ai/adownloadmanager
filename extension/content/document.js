// Page MAIN-world non-destructive media sniffer.
// Discovers Media Streams (HLS/DASH + Live hints), standalone audio/video, external subtitles (SRT/VTT),
// and hot-pushed declarative JSON Site Rules without breaking playback.
(() => {
  if (window.__adm_doc_hooked__) return;
  window.__adm_doc_hooked__ = true;

  const SNIFF_CHANNEL = "__ADM_MEDIA_SNIFF__";
  const RULES_CHANNEL = "__ADM_SITE_RULES__";
  const SNAPSHOT_CHANNEL = "__ADM_CAPTURE_SNAPSHOT__";
  const FORBIDDEN_GLOBALS = new Set(["__proto__", "prototype", "constructor"]);
  const DEFAULT_EXTS = [
    "mp4", "mkv", "webm", "flv", "ts", "mp3", "aac", "m4a", "flac", "srt", "vtt",
  ];
  let activeSiteRules = [];
  let activeCaptureRules = [];
  let mediaPanelConfig = { custom_extensions: DEFAULT_EXTS, min_size_kb: 512 };

  window.addEventListener("message", (ev) => {
    if (ev.source !== window || ev.data?.channel !== RULES_CHANNEL) return;
    if (Array.isArray(ev.data.rules)) activeSiteRules = ev.data.rules;
    if (Array.isArray(ev.data.captureRules)) activeCaptureRules = ev.data.captureRules;
    if (ev.data.mediaPanel && typeof ev.data.mediaPanel === "object") {
      mediaPanelConfig = ev.data.mediaPanel;
    }
  });

  function notify(url, kind, preview, isDrmHint, extra = {}) {
    try {
      window.postMessage(
        {
          channel: SNIFF_CHANNEL,
          url,
          kind,
          contentType: extra.contentType || "",
          sizeBytes: typeof extra.sizeBytes === "number" ? extra.sizeBytes : null,
          label: extra.label || null,
          isDrmHint: !!isDrmHint,
          isLive: !!extra.isLive,
          preview: preview ? String(preview).slice(0, 2048) : null,
        },
        "*"
      );
    } catch {}
  }

  function parseTotalSize(contentRange, contentLength) {
    if (contentRange) {
      const m = String(contentRange).match(/\/\s*(\d+)\s*$/);
      if (m) {
        const total = Number(m[1]);
        if (Number.isFinite(total) && total >= 0) return total;
      }
    }
    if (contentLength && /^\d+$/.test(String(contentLength).trim())) {
      const len = Number(String(contentLength).trim());
      if (Number.isFinite(len) && len >= 0) return len;
    }
    return null;
  }

  function extractUrlExt(url) {
    const clean = String(url || "").split("?")[0].split("#")[0];
    const last = clean.split(/[\\/]/).pop() || "";
    const dot = last.lastIndexOf(".");
    return dot > 0 && dot < last.length - 1 ? last.slice(dot + 1).toLowerCase() : "";
  }

  function isConfiguredExt(ext) {
    if (!ext) return false;
    const list = Array.isArray(mediaPanelConfig?.custom_extensions)
      ? mediaPanelConfig.custom_extensions
      : DEFAULT_EXTS;
    return list.includes("*") || list.includes(ext);
  }

  function getAllActiveRules() {
    return [...activeCaptureRules, ...activeSiteRules].filter((r) => r && r.enabled !== false);
  }

  function collectRuleUrlPatterns(rule) {
    const pats = [...(rule.response_url_patterns || []), ...(rule.subtitle_url_patterns || [])];
    if (rule.fields && typeof rule.fields === "object") {
      for (const sources of Object.values(rule.fields)) {
        for (const src of Array.isArray(sources) ? sources : []) {
          if (src?.kind === "response_json" && Array.isArray(src.url_patterns)) {
            pats.push(...src.url_patterns);
          }
        }
      }
    }
    return pats;
  }

  function hasActiveSubtitleProtocol(protocol) {
    return getAllActiveRules().some((r) => String(r.subtitle_protocol || "") === protocol);
  }

  function looksInspectableText(url, contentType) {
    const ct = (contentType || "").toLowerCase();
    if (/\.(m3u8|mpd|vtt|srt|ass|ssa|ttml|dfxp)(\?|#|$)/i.test(url)) return true;
    if (
      ct.includes("mpegurl") ||
      ct.includes("dash+xml") ||
      ct.includes("text/vtt") ||
      ct.includes("ttml+xml") ||
      ct.includes("subrip") ||
      ct.includes("text/srt") ||
      ct.includes("application/json") ||
      ct.includes("text/plain") ||
      ct.includes("application/xml") ||
      ct.includes("text/xml")
    ) {
      return true;
    }
    return getAllActiveRules().some((r) =>
      collectRuleUrlPatterns(r).some((p) => {
        try {
          return new RegExp(p, "i").test(url);
        } catch {
          return url.toLowerCase().includes(String(p).toLowerCase());
        }
      })
    );
  }

  function looksBinaryMedia(url, contentType) {
    const ct = (contentType || "").split(";")[0].trim().toLowerCase();
    if (ct.startsWith("video/") || ct.startsWith("audio/") || ct === "application/ogg") return true;
    if (/^(text\/html|text\/css|image\/|font\/|application\/javascript|text\/javascript)/i.test(ct)) {
      return false;
    }
    if (
      /\.m4s(\?|#|$)/i.test(url) ||
      /\/media-(?:video|audio)-/i.test(url) ||
      /\/videoplayback\?/i.test(url) ||
      /DASH_AUDIO|DASH_\d+/i.test(url) ||
      /[?&]mime_type=(?:video|audio)_/i.test(url)
    ) {
      return true;
    }
    const ext = extractUrlExt(url);
    return !!(ext && ext !== "m3u8" && ext !== "mpd" && isConfiguredExt(ext));
  }

  function detectLiveFromHead(kind, head) {
    if (!head) return false;
    if (kind === "hls") {
      if (!head.startsWith("#EXTM3U")) return false;
      if (/#EXT-X-STREAM-INF\b/i.test(head)) return false;
      if (/#EXT-X-ENDLIST\b/i.test(head)) return false;
      if (/#EXT-X-PLAYLIST-TYPE\s*:\s*VOD\b/i.test(head)) return false;
      return (
        /#EXT-X-PLAYLIST-TYPE\s*:\s*EVENT\b/i.test(head) ||
        /#EXTINF\s*:/i.test(head) ||
        /#EXT-X-TARGETDURATION\s*:/i.test(head) ||
        /#EXT-X-MEDIA-SEQUENCE\s*:/i.test(head)
      );
    }
    if (kind === "dash") {
      return /<MPD\b[^>]*\btype\s*=\s*["']dynamic["']/i.test(head);
    }
    return false;
  }

  function classifyAndEmit(url, contentType, text, sizeBytes) {
    const ct = (contentType || "").split(";")[0].trim().toLowerCase();
    const head = (text || "").trimStart();
    if (hasActiveSubtitleProtocol("youtube_timedtext") && /\/api\/timedtext/i.test(url)) {
      try {
        window.postMessage({ channel: "__ADM_TIMEDTEXT_CONTEXT__", url }, "*");
      } catch {}
    }
    if (
      ct.includes("ttml+xml") ||
      /\.(ass|ssa|ttml|dfxp)(\?|#|$)/i.test(url) ||
      head.startsWith("[Script Info]") ||
      /^<\?xml[^>]*>[\s\S]{0,200}<tt\b|^<tt\b/i.test(head)
    ) {
      try {
        window.postMessage(
          { channel: "__ADM_SUBTITLE_SNIFF__", url, contentType: ct, preview: head.slice(0, 1024) },
          "*"
        );
      } catch {}
      return;
    }
    const drmHint =
      /METHOD\s*=\s*SAMPLE-AES/i.test(head) ||
      /<ContentProtection\b/i.test(head) ||
      /edef8ba9-79d6-4ace-a3c8-27dcd51d21ed/i.test(head) ||
      /9a04f079-9840-4286-ab92-e65be0885f95/i.test(head) ||
      /94ce86fb-07ff-4f43-adb8-93d2fa968ca2/i.test(head) ||
      /com\.apple\.streamingkeydelivery/i.test(head);

    if (ct.includes("mpegurl") || /\.m3u8(\?|#|$)/i.test(url) || head.startsWith("#EXTM3U")) {
      notify(url, "hls", head, drmHint, {
        contentType: ct,
        sizeBytes,
        isLive: detectLiveFromHead("hls", head),
      });
      return;
    }
    if (ct.includes("dash+xml") || /\.mpd(\?|#|$)/i.test(url) || head.includes("<MPD")) {
      notify(url, "dash", head, drmHint, {
        contentType: ct,
        sizeBytes,
        isLive: detectLiveFromHead("dash", head),
      });
      return;
    }
    if (ct === "text/vtt" || /\.vtt(\?|#|$)/i.test(url) || /^WEBVTT(?:\s|$)/i.test(head)) {
      notify(url, "vtt", head, false, { contentType: ct || "text/vtt", sizeBytes });
      return;
    }
    if (
      ct === "application/x-subrip" ||
      ct === "text/srt" ||
      /\.srt(\?|#|$)/i.test(url) ||
      /^\d+\r?\n\d{2}:\d{2}:\d{2},\d{3}\s*-->/m.test(head)
    ) {
      notify(url, "srt", head, false, { contentType: ct || "application/x-subrip", sizeBytes });
      return;
    }

    if (text && getAllActiveRules().length > 0) {
      window.postMessage(
        {
          channel: "__ADM_RULE_INSPECT__",
          url,
          text: String(text).slice(0, 200_000),
        },
        "*"
      );
    }
  }

  // 1. Hook window.fetch via resp.clone() (ReadableStream.tee()) on inspectable & media responses
  const origFetch = window.fetch;
  if (typeof origFetch === "function") {
    window.fetch = function (input) {
      const reqUrl = typeof input === "string" ? input : input?.url || "";
      const promise = origFetch.apply(this, arguments);
      return promise.then((resp) => {
        try {
          if (resp && resp.ok && resp.body && typeof resp.clone === "function") {
            const finalUrl = resp.url || reqUrl;
            const ct = resp.headers?.get("content-type") || "";
            const sizeBytes = parseTotalSize(
              resp.headers?.get("content-range"),
              resp.headers?.get("content-length")
            );
            if (looksInspectableText(finalUrl, ct)) {
              resp
                .clone()
                .text()
                .then((txt) => classifyAndEmit(finalUrl, ct, txt, sizeBytes))
                .catch(() => {});
            } else if (looksBinaryMedia(finalUrl, ct)) {
              notify(finalUrl, extractUrlExt(finalUrl) || "", null, false, { contentType: ct, sizeBytes });
              try {
                const reader = resp.clone().body?.getReader?.();
                if (reader) {
                  reader.read().then(({ value }) => {
                    if (value) window.__adm_mse_hook__?.recordChunk(finalUrl, ct, value);
                    return reader.cancel().catch(() => {});
                  }).catch(() => {});
                }
              } catch {}
            }
          }
        } catch {}
        return resp;
      });
    };
  }

  function readXhrHeaders(xhr) {
    const map = {};
    try {
      const raw = xhr.getAllResponseHeaders() || "";
      for (const line of raw.split(/\r?\n/)) {
        const idx = line.indexOf(":");
        if (idx <= 0) continue;
        const name = line.slice(0, idx).trim().toLowerCase();
        const val = line.slice(idx + 1).trim();
        if (name && !(name in map)) map[name] = val;
      }
    } catch {}
    return map;
  }

  // 2. Hook XMLHttpRequest.prototype.open/send
  const origOpen = XMLHttpRequest.prototype.open;
  const origSend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.open = function (method, url) {
    this.__adm_url = typeof url === "string" ? url : String(url || "");
    return origOpen.apply(this, arguments);
  };
  XMLHttpRequest.prototype.send = function () {
    const url = this.__adm_url || "";
    this.addEventListener("load", () => {
      try {
        if (this.status !== 200 && this.status !== 206) return;
        const finalUrl = this.responseURL || url;
        // Parse from getAllResponseHeaders() so unexposed CORS headers never emit
        // Chromium's "Refused to get unsafe header" console error.
        const hdrs = readXhrHeaders(this);
        const ct = hdrs["content-type"] || "";
        const sizeBytes = parseTotalSize(hdrs["content-range"], hdrs["content-length"]);
        if (looksInspectableText(finalUrl, ct)) {
          const txt =
            this.responseType === "" || this.responseType === "text"
              ? this.responseText
              : this.responseType === "json" && this.response != null
              ? JSON.stringify(this.response)
              : "";
          classifyAndEmit(finalUrl, ct, txt, sizeBytes);
        } else if (looksBinaryMedia(finalUrl, ct)) {
          notify(finalUrl, extractUrlExt(finalUrl) || "", null, false, { contentType: ct, sizeBytes });
          if (this.responseType === "arraybuffer" && this.response instanceof ArrayBuffer) {
            window.__adm_mse_hook__?.recordChunk(finalUrl, ct, this.response);
          }
        }
      } catch {}
    });
    return origSend.apply(this, arguments);
  };

  // 3. Emit structured player DASH tracks (Bilibili __playinfo__, YouTube streamingData)
  //    and YouTube caption metadata when present.
  const emittedStructuredUrls = new Set();
  function emitStructuredDashTracks() {
    try {
      const dash = window.__playinfo__?.data?.dash;
      if (dash) {
        const pushBili = (arr, fallbackMime) => {
          for (const item of Array.isArray(arr) ? arr : []) {
            const url = item?.baseUrl || item?.base_url || item?.backupUrl?.[0];
            if (!url || emittedStructuredUrls.has(url)) continue;
            emittedStructuredUrls.add(url);
            const mime = item.mimeType || item.mime_type || fallbackMime;
            const ct = item.codecs ? `${mime}; codecs="${item.codecs}"` : mime;
            const lbl = item.height ? `${item.height}p` : null;
            notify(url, mime.startsWith("audio/") ? "m4a" : "mp4", null, false, {
              contentType: ct,
              label: lbl,
            });
          }
        };
        pushBili(dash.video, "video/mp4");
        pushBili(dash.audio, "audio/mp4");
      }
    } catch {}
    try {
      const formats = window.ytInitialPlayerResponse?.streamingData?.adaptiveFormats;
      for (const f of Array.isArray(formats) ? formats : []) {
        const url = f?.url;
        if (!url || emittedStructuredUrls.has(url)) continue;
        emittedStructuredUrls.add(url);
        const ct = f.mimeType || "";
        const sizeBytes = f.contentLength && /^\d+$/.test(String(f.contentLength))
          ? Number(f.contentLength)
          : null;
        notify(url, ct.includes("webm") ? "webm" : ct.startsWith("audio/") ? "m4a" : "mp4", null, false, {
          contentType: ct,
          sizeBytes,
          label: f.qualityLabel || null,
        });
      }
    } catch {}
  }

  function collectDeclaredGlobalRoots() {
    const roots = new Set();
    for (const rule of getAllActiveRules()) {
      if (!rule.fields || typeof rule.fields !== "object") continue;
      for (const sources of Object.values(rule.fields)) {
        for (const src of Array.isArray(sources) ? sources : []) {
          if (src?.kind !== "global" || !src.path) continue;
          const head = String(src.path).replace(/\[.*$/, "").split(".")[0].trim();
          if (head && !FORBIDDEN_GLOBALS.has(head)) roots.add(head);
        }
      }
    }
    return Array.from(roots);
  }

  function safeReadGlobalRoot(rootName) {
    try {
      let val = Object.prototype.hasOwnProperty.call(window, rootName) ? window[rootName] : undefined;
      if (val === undefined) {
        const el = document.getElementById(rootName);
        if (el && typeof el.textContent === "string" && el.textContent.trim()) {
          val = el.textContent;
        }
      }
      if (val == null || typeof val === "function") return undefined;
      if (typeof val === "string") return val.slice(0, 300_000);
      if (typeof val === "number" || typeof val === "boolean") return val;
      if (typeof val === "object" && !(val instanceof Node)) {
        const serialized = JSON.stringify(val);
        if (serialized && serialized.length <= 300_000) return JSON.parse(serialized);
      }
    } catch {}
    return undefined;
  }

  function emitCaptureSnapshots() {
    const roots = collectDeclaredGlobalRoots();
    if (!roots.length) return;
    const globals = {};
    let count = 0;
    for (const name of roots) {
      const snap = safeReadGlobalRoot(name);
      if (snap !== undefined) {
        globals[name] = snap;
        count++;
      }
    }
    if (count > 0) {
      try {
        window.postMessage({ channel: SNAPSHOT_CHANNEL, url: location.href, globals }, "*");
      } catch {}
    }
  }

  function emitInitialPlayerCaptions() {
    emitStructuredDashTracks();
    emitCaptureSnapshots();
    try {
      if (!hasActiveSubtitleProtocol("youtube_timedtext")) return;
      const resp = window.ytInitialPlayerResponse;
      if (resp?.captions?.playerCaptionsTracklistRenderer) {
        window.postMessage(
          {
            channel: "__ADM_SUBTITLE_PLAYER_DATA__",
            url: location.href,
            protocol: "youtube_timedtext",
            data: { captions: resp.captions },
          },
          "*"
        );
      }
    } catch {}
  }
  window.addEventListener("message", (ev) => {
    if (ev.source === window && ev.data?.channel === RULES_CHANNEL) {
      setTimeout(emitInitialPlayerCaptions, 100);
    }
  });
  setTimeout(emitInitialPlayerCaptions, 600);
  window.addEventListener("yt-navigate-finish", () => setTimeout(emitInitialPlayerCaptions, 300));
  window.addEventListener("popstate", () => setTimeout(emitCaptureSnapshots, 200));
  window.addEventListener("hashchange", () => setTimeout(emitCaptureSnapshots, 200));
})();
