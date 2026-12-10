// Content Script: injects MAIN-world sniffer, applies host Site Rules,
// powers the Shadow DOM floating video bar, and tracks modifier keys.
(() => {
  if (window.__adm_cs_init__) return;
  window.__adm_cs_init__ = true;

  let matchedRules = [];

  // Inject MAIN-world script at document_start
  try {
    const s = document.createElement("script");
    s.src = chrome.runtime.getURL("document.js");
    s.onload = () => {
      s.remove();
      pushRulesToMainWorld();
    };
    (document.head || document.documentElement).appendChild(s);
  } catch {}

  function pushRulesToMainWorld() {
    try {
      window.postMessage({ channel: "__ADM_SITE_RULES__", rules: matchedRules }, "*");
    } catch {}
  }

  function extractPageTitle() {
    for (const rule of matchedRules) {
      if (rule.title_selector) {
        try {
          const el = document.querySelector(rule.title_selector);
          const txt = el?.getAttribute?.("content") || el?.textContent || "";
          if (txt.trim()) return txt.trim();
        } catch {}
      }
    }
    const ogTitle =
      document.head?.querySelector('meta[property="og:title"]')?.getAttribute("content") || "";
    return (document.title || ogTitle || "").trim();
  }

  function reportSniffedMedia(mediaUrl, mediaKind, preview, isDrmHint) {
    const pageTitle = extractPageTitle();
    const entry = {
      mediaUrl,
      mediaKind,
      pageUrl: location.href,
      pageTitle,
      preview: preview || null,
      isDrmHint: !!isDrmHint,
    };
    window.__adm_floating_bar__?.addMedia(entry);
    chrome.runtime
      .sendMessage({
        kind: "media_sniffed",
        ...entry,
      })
      .catch(() => {});
  }

  // Fetch active Site Rules for this host from background service worker
  function syncSiteRules(allRules, autoBest) {
    if (globalThis.AdmRules) {
      matchedRules = globalThis.AdmRules.matchSiteRulesForHost(location.hostname, allRules || []);
    }
    if (typeof autoBest === "boolean") {
      window.__adm_floating_bar__?.setAutoBestQuality(autoBest);
    }
    pushRulesToMainWorld();
  }

  chrome.runtime
    .sendMessage({ kind: "get_site_rules" })
    .then((resp) => {
      if (resp) syncSiteRules(resp.siteRules, resp.mediaAutoBestQuality);
    })
    .catch(() => {});

  // Receive sniffed manifests & Site Rule inspection payloads from document.js
  window.addEventListener("message", (ev) => {
    if (ev.source !== window || !ev.data) return;
    if (ev.data.channel === "__ADM_MEDIA_SNIFF__") {
      reportSniffedMedia(ev.data.url, ev.data.kind, ev.data.preview, ev.data.isDrmHint);
    } else if (ev.data.channel === "__ADM_RULE_INSPECT__" && globalThis.AdmRules) {
      for (const rule of matchedRules) {
        const extracted = globalThis.AdmRules.extractMediaFromSiteRule(
          rule,
          ev.data.url,
          ev.data.text
        );
        for (const item of extracted) {
          reportSniffedMedia(item.mediaUrl, item.mediaKind, null, false);
        }
      }
    }
  });

  // Receive real-time Site Rule hot updates & passive webRequest-sniffed media from background.js
  chrome.runtime.onMessage.addListener((msg) => {
    if (msg?.kind === "site_rules_updated") {
      syncSiteRules(msg.siteRules, msg.mediaAutoBestQuality);
    } else if (msg?.kind === "tab_media_detected" && msg.entry) {
      window.__adm_floating_bar__?.addMedia(msg.entry);
    }
  });

  // Track Alt / Option key state (hold Alt/Option while clicking a link to suppress ADM)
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
