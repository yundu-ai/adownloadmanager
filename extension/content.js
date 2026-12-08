// Content Script: injects MAIN-world sniffer, forwards detected HLS/DASH streams,
// and tracks Alt-key state so users can hold Alt to suppress ADM interception.
(() => {
  if (window.__adm_cs_init__) return;
  window.__adm_cs_init__ = true;

  // Inject MAIN-world script at document_start
  try {
    const s = document.createElement("script");
    s.src = chrome.runtime.getURL("document.js");
    s.onload = () => s.remove();
    (document.head || document.documentElement).appendChild(s);
  } catch {}

  // Receive sniffed manifests from document.js
  window.addEventListener("message", (ev) => {
    if (ev.source !== window || !ev.data || ev.data.channel !== "__ADM_MEDIA_SNIFF__") {
      return;
    }
    const ogTitle =
      document.head?.querySelector('meta[property="og:title"]')?.getAttribute("content") || "";
    const bestTitle = (document.title || ogTitle || "").trim();
    chrome.runtime
      .sendMessage({
        kind: "media_sniffed",
        mediaUrl: ev.data.url,
        mediaKind: ev.data.kind,
        pageUrl: location.href,
        pageTitle: bestTitle,
        preview: ev.data.preview || null,
      })
      .catch(() => {});
  });

  // Track Alt key state (hold Alt while clicking a link to let browser handle download)
  let altHeld = false;
  const syncAlt = (held) => {
    if (held === altHeld) return;
    altHeld = held;
    chrome.runtime.sendMessage({ kind: "alt_state", held }).catch(() => {});
  };
  window.addEventListener("keydown", (e) => { if (e.key === "Alt") syncAlt(true); }, true);
  window.addEventListener("keyup", (e) => { if (e.key === "Alt") syncAlt(false); }, true);
  window.addEventListener("blur", () => syncAlt(false));
})();
