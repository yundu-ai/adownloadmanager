// Page MAIN-world non-destructive media manifest sniffer.
// Hooks `fetch` (via ReadableStream.tee() so the video player stream is untouched)
// and `XMLHttpRequest` to detect HLS (.m3u8) and DASH (.mpd) manifests.
(() => {
  if (window.__adm_doc_hooked__) return;
  window.__adm_doc_hooked__ = true;

  const MANIFEST_URL_RE = /\.(m3u8|mpd)(\?|$)/i;
  const CHANNEL = "__ADM_MEDIA_SNIFF__";

  function notify(url, kind, preview) {
    try {
      window.postMessage(
        {
          channel: CHANNEL,
          url,
          kind,
          preview: preview ? String(preview).slice(0, 2048) : null,
        },
        "*"
      );
    } catch {}
  }

  function classify(url, contentType, textHead) {
    const ct = (contentType || "").toLowerCase();
    if (
      ct.includes("mpegurl") ||
      /\.m3u8(\?|$)/i.test(url) ||
      (textHead && textHead.trimStart().startsWith("#EXTM3U"))
    ) {
      return "hls";
    }
    if (
      ct.includes("dash+xml") ||
      /\.mpd(\?|$)/i.test(url) ||
      (textHead && textHead.includes("<MPD"))
    ) {
      return "dash";
    }
    return null;
  }

  // 1. Hook window.fetch using ReadableStream.prototype.tee()
  const origFetch = window.fetch;
  if (typeof origFetch === "function") {
    window.fetch = function (input, init) {
      const reqUrl = typeof input === "string" ? input : input?.url || "";
      const promise = origFetch.apply(this, arguments);
      if (MANIFEST_URL_RE.test(reqUrl)) {
        return promise.then((resp) => {
          try {
            if (resp && resp.ok && resp.body && typeof resp.clone === "function") {
              const ct = resp.headers?.get("content-type") || "";
              // Clone uses ReadableStream.tee() internally without disturbing caller reads.
              resp
                .clone()
                .text()
                .then((txt) => {
                  const kind = classify(resp.url || reqUrl, ct, txt);
                  if (kind) notify(resp.url || reqUrl, kind, txt);
                })
                .catch(() => {});
            }
          } catch {}
          return resp;
        });
      }
      return promise;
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
    if (MANIFEST_URL_RE.test(url)) {
      this.addEventListener("load", () => {
        try {
          const finalUrl = this.responseURL || url;
          const ct = this.getResponseHeader("content-type") || "";
          const txt =
            this.responseType === "" || this.responseType === "text"
              ? this.responseText
              : "";
          const kind = classify(finalUrl, ct, txt);
          if (kind) notify(finalUrl, kind, txt);
        } catch {}
      });
    }
    return origSend.apply(this, arguments);
  };
})();
