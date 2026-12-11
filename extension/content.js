// Content Script: injects MAIN-world sniffer, applies host Site Rules,
// powers the Shadow DOM floating video bar, collects links for bulk capture,
// and handles cross-platform Alt/Option suppression & customizable force-capture hotkeys.
(() => {
  if (window.__adm_cs_init__) return;
  window.__adm_cs_init__ = true;

  let matchedRules = [];
  let forceCaptureHotkey = "Alt+Shift";
  let bypassCaptureHotkey = "Alt";
  let currentModifierMode = "normal";
  const heldKeys = new Set();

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
    chrome.runtime.sendMessage({ kind: "media_sniffed", ...entry }).catch(() => {});
  }

  function syncSiteRules(allRules, autoBest, forceHotkey, bypassHotkey) {
    if (globalThis.AdmRules) {
      matchedRules = globalThis.AdmRules.matchSiteRulesForHost(location.hostname, allRules || []);
    }
    if (typeof autoBest === "boolean") {
      window.__adm_floating_bar__?.setAutoBestQuality(autoBest);
    }
    if (typeof forceHotkey === "string" && forceHotkey.trim()) {
      forceCaptureHotkey = forceHotkey.trim();
    }
    if (typeof bypassHotkey === "string" && bypassHotkey.trim()) {
      bypassCaptureHotkey = bypassHotkey.trim();
    }
    pushRulesToMainWorld();
  }

  function collectDomLinks(scope) {
    const raw = [];
    const pushNodeLinks = (root) => {
      if (!root?.querySelectorAll) return;
      for (const a of root.querySelectorAll("a[href]")) {
        raw.push({ href: a.getAttribute("href"), text: a.textContent || "", kind: "link" });
      }
      for (const m of root.querySelectorAll("video[src], video source[src]")) {
        raw.push({ href: m.getAttribute("src"), text: "", kind: "video" });
      }
      for (const m of root.querySelectorAll("audio[src], audio source[src]")) {
        raw.push({ href: m.getAttribute("src"), text: "", kind: "audio" });
      }
      for (const img of root.querySelectorAll("img[src]")) {
        raw.push({ href: img.getAttribute("src"), text: img.getAttribute("alt") || "", kind: "image" });
      }
    };

    if (scope === "selection") {
      const sel = window.getSelection();
      if (sel && sel.rangeCount > 0) {
        for (let i = 0; i < sel.rangeCount; i++) {
          const frag = sel.getRangeAt(i).cloneContents();
          pushNodeLinks(frag);
        }
        const text = sel.toString() || "";
        for (const m of text.matchAll(/https?:\/\/[^\s"'<>()]+/gi)) {
          raw.push({ href: m[0], text: "", kind: "link" });
        }
      }
    } else {
      pushNodeLinks(document);
    }

    return globalThis.AdmBulk
      ? globalThis.AdmBulk.extractLinksFromEntries(raw, location.href)
      : [];
  }

  chrome.runtime
    .sendMessage({ kind: "get_site_rules" })
    .then((resp) => {
      if (resp) {
        syncSiteRules(
          resp.siteRules,
          resp.mediaAutoBestQuality,
          resp.forceCaptureHotkey,
          resp.bypassCaptureHotkey
        );
      }
    })
    .catch(() => {});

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

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (msg?.kind === "site_rules_updated") {
      syncSiteRules(
        msg.siteRules,
        msg.mediaAutoBestQuality,
        msg.forceCaptureHotkey,
        msg.bypassCaptureHotkey
      );
    } else if (msg?.kind === "tab_media_detected" && msg.entry) {
      window.__adm_floating_bar__?.addMedia(msg.entry);
    } else if (msg?.kind === "collect_page_links") {
      sendResponse({
        links: collectDomLinks(msg.scope || "all"),
        pageUrl: location.href,
        pageTitle: extractPageTitle(),
      });
      return false;
    }
    return false;
  });

  // Cross-platform dual hotkey tracking (customizable force & bypass combos, including Ins/Del keys)
  const computeHotkeyMode = (ev) => {
    const state = {
      altKey: !!ev?.altKey,
      shiftKey: !!ev?.shiftKey,
      ctrlKey: !!ev?.ctrlKey,
      metaKey: !!ev?.metaKey,
      key: ev?.key || null,
      pressedKeys: heldKeys,
    };
    return globalThis.AdmBulk
      ? globalThis.AdmBulk.evaluateModifierHotkeys(state, forceCaptureHotkey, bypassCaptureHotkey)
      : state.altKey
      ? "suppress"
      : "normal";
  };

  const syncModifiers = (ev) => {
    const mode = computeHotkeyMode(ev);
    if (mode !== currentModifierMode) {
      currentModifierMode = mode;
      chrome.runtime
        .sendMessage({
          kind: "modifier_state",
          mode,
          suppressed: mode === "suppress",
          forced: mode === "force",
        })
        .catch(() => {});
    }
  };
  window.addEventListener(
    "keydown",
    (ev) => {
      const nk = globalThis.AdmBulk?.normalizeHotkeyKey?.(ev.key);
      if (nk) heldKeys.add(nk);
      syncModifiers(ev);
    },
    true
  );
  window.addEventListener(
    "keyup",
    (ev) => {
      const nk = globalThis.AdmBulk?.normalizeHotkeyKey?.(ev.key);
      if (nk) heldKeys.delete(nk);
      syncModifiers({
        altKey: ev.altKey,
        shiftKey: ev.shiftKey,
        ctrlKey: ev.ctrlKey,
        metaKey: ev.metaKey,
      });
    },
    true
  );
  window.addEventListener("blur", () => {
    heldKeys.clear();
    syncModifiers({ altKey: false, shiftKey: false, ctrlKey: false, metaKey: false });
  });

  // Force-capture click interception when holding configured force hotkey (default Alt+Shift / Option+Shift)
  document.addEventListener(
    "click",
    (e) => {
      const mode = computeHotkeyMode(e);
      if (mode !== "force") return;
      const anchor = e.target?.closest?.("a[href]");
      if (!anchor) return;
      let resolved;
      try {
        resolved = new URL(anchor.getAttribute("href"), location.href).toString();
      } catch {
        return;
      }
      if (!/^(https?|ftps?):\/\//i.test(resolved)) return;
      e.preventDefault();
      e.stopPropagation();
      chrome.runtime
        .sendMessage({
          kind: "force_capture_link",
          url: resolved,
          referer: location.href,
        })
        .catch(() => {});
    },
    true
  );
})();
