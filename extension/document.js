// Page MAIN-world non-destructive media sniffer.
// Discovers Media Streams via Content-Type, response body magic (#EXTM3U / <MPD),
// URL patterns, and hot-pushed declarative JSON Site Rules without breaking playback.
(() => {
  if (window.__adm_doc_hooked__) return;
  window.__adm_doc_hooked__ = true;

  const SNIFF_CHANNEL = "__ADM_MEDIA_SNIFF__";
  const RULES_CHANNEL = "__ADM_SITE_RULES__";
  let activeSiteRules = [];

  window.addEventListener("message", (ev) => {
    if (ev.source === window && ev.data?.channel === RULES_CHANNEL && Array.isArray(ev.data.rules)) {
      activeSiteRules = ev.data.rules;
    }
  });

  function notify(url, kind, preview, isDrmHint) {
    try {
      window.postMessage(
        {
          channel: SNIFF_CHANNEL,
          url,
          kind,
          isDrmHint: !!isDrmHint,
          preview: preview ? String(preview).slice(0, 2048) : null,
        },
        "*"
      );
    } catch {}
  }

  function looksInspectableText(url, contentType) {
    const ct = (contentType || "").toLowerCase();
    if (/\.(m3u8|mpd)(\?|#|$)/i.test(url)) return true;
    if (
      ct.includes("mpegurl") ||
      ct.includes("dash+xml") ||
      ct.includes("application/json") ||
      ct.includes("text/plain") ||
      ct.includes("application/xml") ||
      ct.includes("text/xml")
    ) {
      return true;
    }
    return activeSiteRules.some((r) =>
      (r.response_url_patterns || []).some((p) => {
        try {
          return new RegExp(p, "i").test(url);
        } catch {
          return url.toLowerCase().includes(String(p).toLowerCase());
        }
      })
    );
  }

  function classifyAndEmit(url, contentType, text) {
    const ct = (contentType || "").split(";")[0].trim().toLowerCase();
    const head = (text || "").trimStart();
    const drmHint =
      /METHOD\s*=\s*SAMPLE-AES/i.test(head) ||
      /<ContentProtection\b/i.test(head) ||
      /edef8ba9-79d6-4ace-a3c8-27dcd51d21ed/i.test(head) ||
      /9a04f079-9840-4286-ab92-e65be0885f95/i.test(head) ||
      /94ce86fb-07ff-4f43-adb8-93d2fa968ca2/i.test(head) ||
      /com\.apple\.streamingkeydelivery/i.test(head);

    if (ct.includes("mpegurl") || /\.m3u8(\?|#|$)/i.test(url) || head.startsWith("#EXTM3U")) {
      notify(url, "hls", head, drmHint);
      return;
    }
    if (ct.includes("dash+xml") || /\.mpd(\?|#|$)/i.test(url) || head.includes("<MPD")) {
      notify(url, "dash", head, drmHint);
      return;
    }

    // Apply declarative JSON Site Rules to matching API responses
    if (text && activeSiteRules.length > 0) {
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

  // 1. Hook window.fetch via resp.clone() (ReadableStream.tee()) on inspectable text/manifest responses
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
            if (looksInspectableText(finalUrl, ct)) {
              resp
                .clone()
                .text()
                .then((txt) => classifyAndEmit(finalUrl, ct, txt))
                .catch(() => {});
            } else if (/^video\/(mp4|webm)/i.test(ct)) {
              notify(finalUrl, ct.includes("webm") ? "webm" : "mp4", null, false);
            }
          }
        } catch {}
        return resp;
      });
    };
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
        const finalUrl = this.responseURL || url;
        const ct = this.getResponseHeader("content-type") || "";
        if (!looksInspectableText(finalUrl, ct)) return;
        const txt =
          this.responseType === "" || this.responseType === "text"
            ? this.responseText
            : this.responseType === "json" && this.response != null
            ? JSON.stringify(this.response)
            : "";
        classifyAndEmit(finalUrl, ct, txt);
      } catch {}
    });
    return origSend.apply(this, arguments);
  };
})();
