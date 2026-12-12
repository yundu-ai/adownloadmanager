// Content Script: injects MAIN-world sniffer, applies host Site Rules & MediaPanelSettings,
// inspects direct DOM <video>/<audio>/<track> elements, powers the Shadow DOM floating bar,
// collects links for bulk capture, and handles customizable dual hotkeys.
(() => {
  if (window.__adm_cs_init__) return;
  window.__adm_cs_init__ = true;

  let matchedRules = [];
  let matchedCaptureRules = [];
  let forceCaptureHotkey = "Alt+Shift";
  let bypassCaptureHotkey = "Alt";
  let mediaPanelSettings = globalThis.AdmMediaFilter ? globalThis.AdmMediaFilter.normalizeMediaPanelSettings(null) : null;
  let currentModifierMode = "normal";
  let domScanTimer = null, enrichTimer = null, lastEnrichSig = "", hasCaptureTarget = false;
  const reportedDomUrls = new Set(), heldKeys = new Set();
  const captureBuf = globalThis.AdmCapture?.createPageCaptureBuffer?.() || null;
  let latestTimedtextContext = null;
  let tabSubtitleState = { tracks: [], translationLanguages: [] };

  // Inject MAIN-world script at document_start
  try {
    const s = document.createElement("script");
    s.src = chrome.runtime.getURL("content/document.js");
    s.onload = () => { s.remove(); pushRulesToMainWorld(); };
    (document.head || document.documentElement).appendChild(s);
  } catch {}

  function pushRulesToMainWorld() {
    try {
      window.postMessage(
        { channel: "__ADM_SITE_RULES__", rules: matchedRules, captureRules: matchedCaptureRules, mediaPanel: mediaPanelSettings },
        "*"
      );
    } catch {}
  }

  function extractPageTitle() {
    for (const rule of [...matchedCaptureRules, ...matchedRules]) {
      if (rule.title_selector) {
        try {
          const el = document.querySelector(rule.title_selector);
          const txt = el?.getAttribute?.("content") || el?.textContent || "";
          if (txt.trim()) return txt.trim();
        } catch {}
      }
    }
    const ogTitle = document.head?.querySelector('meta[property="og:title"]')?.getAttribute("content") || "";
    return (document.title || ogTitle || "").trim();
  }

  function scheduleCaptureEnrich(force = false) {
    if (!hasCaptureTarget || !globalThis.AdmCapture) return;
    if (force) lastEnrichSig = "";
    if (enrichTimer) clearTimeout(enrichTimer);
    enrichTimer = setTimeout(() => {
      enrichTimer = null;
      const pageTitle = extractPageTitle();
      const snap = globalThis.AdmCapture.collectFieldsForRules(matchedCaptureRules, {
        document, pageUrl: location.href, pageTitle,
        globals: captureBuf?.globals, responses: captureBuf?.responses,
      });
      const sig = `${location.href}|${pageTitle}|${JSON.stringify(snap.fields)}|${(captureBuf?.responses || []).length}`;
      if (!force && sig === lastEnrichSig) return;
      lastEnrichSig = sig;
      chrome.runtime.sendMessage({
        kind: "enrich_capture_for_tab", pageUrl: location.href, host: location.hostname,
        pageTitle, fields: snap.fields, rawSnapshots: snap.rawSnapshots,
      }).then((resp) => {
        if (resp?.ok) window.__adm_floating_bar__?.applyEnrichment?.(resp);
      }).catch(() => {});
    }, 220);
  }

  function reportSniffedMedia(entryInput, bypassFilter = false) {
    if (!entryInput || !entryInput.mediaUrl) return;
    let mediaUrl = entryInput.mediaUrl;
    let mediaKind = entryInput.mediaKind || "";
    let isDrmHint = !!entryInput.isDrmHint;
    let isLive = !!entryInput.isLive;
    let sizeBytes = typeof entryInput.sizeBytes === "number" ? entryInput.sizeBytes : null;
    let mime = entryInput.mime || entryInput.contentType || null;
    let label = entryInput.label || null;
    let trackMeta = null;

    if (!bypassFilter && globalThis.AdmMediaFilter) {
      const classified = globalThis.AdmStreamPairing
        ? globalThis.AdmStreamPairing.classifySniffedCandidate(
            mediaUrl,
            mime || "",
            entryInput.preview || "",
            mediaPanelSettings,
            sizeBytes,
            globalThis.AdmMediaFilter
          )
        : globalThis.AdmMediaFilter.classifyMediaWithSettings(
            mediaUrl,
            mime || "",
            entryInput.preview || "",
            mediaPanelSettings,
            sizeBytes
          );
      if (!classified) return;
      mediaUrl = classified.mediaUrl || mediaUrl;
      mediaKind = classified.kind;
      isDrmHint = isDrmHint || classified.isDrmHint;
      isLive = isLive || classified.isLive;
      if (sizeBytes == null && classified.sizeBytes != null) sizeBytes = classified.sizeBytes;
      trackMeta = classified.trackMeta || null;
      if (!label && trackMeta?.label) label = trackMeta.label;
    }
    if (!mediaKind) return;

    const entry = {
      mediaUrl,
      mediaKind,
      mime,
      pageUrl: location.href,
      pageTitle: entryInput.pageTitle || extractPageTitle(),
      label,
      trackMeta,
      trackRole: trackMeta?.role || null,
      detectedAt: Date.now(),
      preview: entryInput.preview || null,
      isDrmHint,
      isLive,
      sizeBytes,
    };
    window.__adm_floating_bar__?.addMedia(entry);
    chrome.runtime.sendMessage({ kind: "media_sniffed", ...entry }).catch(() => {});
    hasCaptureTarget = true;
    scheduleCaptureEnrich();
  }

  function reportSniffedSubtitles(tracks, translationLanguages, replaceProtocol, replaceCid) {
    if (!globalThis.AdmSubtitles) return;
    tabSubtitleState.tracks = globalThis.AdmSubtitles.mergeAndDeduplicateSubtitles(
      tabSubtitleState.tracks, tracks || [], { replaceProtocol, replaceCid }
    );
    if (Array.isArray(translationLanguages) && translationLanguages.length > 0) {
      tabSubtitleState.translationLanguages = translationLanguages;
    }
    const payload = {
      kind: "subtitles_sniffed", tracks: tabSubtitleState.tracks,
      translationLanguages: tabSubtitleState.translationLanguages, timedtextContext: latestTimedtextContext,
      replaceProtocol: replaceProtocol || null, replaceCid: replaceCid || null,
      pageUrl: location.href, pageTitle: extractPageTitle(),
    };
    window.__adm_floating_bar__?.setSubtitles?.(payload);
    chrome.runtime.sendMessage(payload).catch(() => {});
    hasCaptureTarget = true;
    scheduleCaptureEnrich();
  }

  function scanDomMedia() {
    if (globalThis.AdmSubtitles && document?.querySelectorAll) {
      const trackEls = Array.from(document.querySelectorAll("video track[src], audio track[src]"));
      if (trackEls.length > 0) {
        const subTracks = globalThis.AdmSubtitles.extractDomTrackSubtitles(
          trackEls.map((el) => ({
            src: el.getAttribute("src"),
            srclang: el.getAttribute("srclang") || "",
            label: el.getAttribute("label") || "",
            kind: el.getAttribute("kind") || "subtitles",
            default: el.hasAttribute("default"),
          })),
          location.href
        );
        if (subTracks.length > 0) reportSniffedSubtitles(subTracks, [], null, null);
      }
    }
    if (!globalThis.AdmPanelModel || !document?.querySelectorAll) return;
    const found = globalThis.AdmPanelModel.collectDomMediaElements(
      document,
      location.href,
      extractPageTitle(),
      mediaPanelSettings
    );
    for (const item of found) {
      if (reportedDomUrls.has(item.mediaUrl)) continue;
      reportedDomUrls.add(item.mediaUrl);
      reportSniffedMedia(item, true);
    }
  }

  function scheduleDomMediaScan() {
    if (domScanTimer) return;
    domScanTimer = setTimeout(() => {
      domScanTimer = null;
      scanDomMedia();
    }, 450);
  }

  function syncSiteRules(allRules, autoBest, forceHotkey, bypassHotkey, mediaPanel, subtitlePreferences, captureRules) {
    if (globalThis.AdmRules) matchedRules = globalThis.AdmRules.matchSiteRulesForHost(location.hostname, allRules || []);
    matchedCaptureRules = globalThis.AdmCapture
      ? globalThis.AdmCapture.matchCaptureRulesForHost(location.hostname, captureRules || [], allRules || [])
      : matchedRules;
    if (typeof autoBest === "boolean") window.__adm_floating_bar__?.setAutoBestQuality(autoBest);
    if (subtitlePreferences) window.__adm_floating_bar__?.setSubtitlePreferences?.(subtitlePreferences);
    if (typeof forceHotkey === "string" && forceHotkey.trim()) forceCaptureHotkey = forceHotkey.trim();
    if (typeof bypassHotkey === "string" && bypassHotkey.trim()) bypassCaptureHotkey = bypassHotkey.trim();
    if (mediaPanel !== undefined && globalThis.AdmMediaFilter) {
      mediaPanelSettings = globalThis.AdmMediaFilter.normalizeMediaPanelSettings(mediaPanel);
      window.__adm_floating_bar__?.setMediaPanelSettings(mediaPanelSettings);
      window.__adm_selection_bubble__?.setMediaPanelSettings(mediaPanelSettings);
      reportedDomUrls.clear();
      scheduleDomMediaScan();
    }
    pushRulesToMainWorld();
    if (hasCaptureTarget) scheduleCaptureEnrich(true);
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

  window.__adm_collect_dom_links__ = collectDomLinks;
  window.__adm_extract_page_title__ = extractPageTitle;

  chrome.runtime
    .sendMessage({ kind: "get_site_rules" })
    .then((resp) => {
      if (resp) {
        syncSiteRules(
          resp.siteRules, resp.mediaAutoBestQuality, resp.forceCaptureHotkey,
          resp.bypassCaptureHotkey, resp.mediaPanel, resp.subtitlePreferences, resp.captureRules
        );
      }
    })
    .catch(() => {});

  const startDomWatcher = () => {
    scanDomMedia();
    if (document.body) {
      const mo = new MutationObserver(() => scheduleDomMediaScan());
      mo.observe(document.body, { childList: true, subtree: true });
    }
  };
  document.addEventListener("play", () => scheduleCaptureEnrich(true), true);
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", startDomWatcher, { once: true });
  } else {
    startDomWatcher();
  }

  window.addEventListener("message", (ev) => {
    if (ev.source !== window || !ev.data) return;
    if (ev.data.channel === "__ADM_MEDIA_SNIFF__") {
      reportSniffedMedia(
        {
          mediaUrl: ev.data.url,
          mediaKind: ev.data.kind,
          contentType: ev.data.contentType,
          sizeBytes: ev.data.sizeBytes,
          label: ev.data.label || null,
          preview: ev.data.preview,
          isDrmHint: ev.data.isDrmHint,
          isLive: ev.data.isLive,
        },
        false
      );
    } else if (ev.data.channel === "__ADM_TIMEDTEXT_CONTEXT__" && globalThis.AdmSubtitles) {
      const ctx = globalThis.AdmSubtitles.captureTimedtextContext(ev.data.url);
      if (ctx) {
        latestTimedtextContext = ctx;
        const refreshed = tabSubtitleState.tracks.map((t) =>
          t.protocol === "youtube_timedtext"
            ? { ...t, url: globalThis.AdmSubtitles.attachTimedtextContext(t.url, ctx, t.target_language) }
            : t
        );
        if (refreshed.length > 0) reportSniffedSubtitles(refreshed, [], "youtube_timedtext", null);
      }
    } else if (ev.data.channel === "__ADM_SUBTITLE_SNIFF__" && globalThis.AdmSubtitles) {
      const classified = globalThis.AdmSubtitles.classifySubtitleResponse(
        ev.data.url,
        ev.data.contentType || "",
        ev.data.preview || ""
      );
      if (classified) {
        reportSniffedSubtitles(
          [{
            id: `sniff_${classified.formatHint}_${String(ev.data.url).slice(-24)}`,
            url: ev.data.url,
            language: "und",
            label: `Subtitle (${classified.formatHint.toUpperCase()})`,
            source_kind: "generic",
            format_hint: classified.formatHint,
            is_default: false,
            is_translatable: false,
            base_track_id: null,
            target_language: null,
            protocol: "generic",
            headers: { Referer: location.href },
          }],
          [],
          null,
          null
        );
      }
    } else if (ev.data.channel === "__ADM_SUBTITLE_PLAYER_DATA__" && globalThis.AdmSubtitles) {
      if (ev.data.protocol === "youtube_timedtext" && ev.data.data) {
        const yt = globalThis.AdmSubtitles.extractYouTubeTracks(ev.data.data, latestTimedtextContext);
        if (yt.tracks.length > 0) {
          reportSniffedSubtitles(yt.tracks, yt.translationLanguages, "youtube_timedtext", null);
        }
      }
    } else if (ev.data.channel === "__ADM_CAPTURE_SNAPSHOT__" && ev.data.globals) {
      captureBuf?.mergeGlobals(ev.data.globals);
      scheduleCaptureEnrich();
    } else if (ev.data.channel === "__ADM_RULE_INSPECT__" && globalThis.AdmRules) {
      captureBuf?.recordResponse(ev.data.url, ev.data.text);
      const inspectRules = matchedCaptureRules.length > 0 ? matchedCaptureRules : matchedRules;
      for (const rule of inspectRules) {
        const extracted = globalThis.AdmRules.extractMediaFromSiteRule(rule, ev.data.url, ev.data.text);
        for (const item of extracted) {
          reportSniffedMedia({ mediaUrl: item.mediaUrl, mediaKind: item.mediaKind, isDrmHint: false }, true);
        }
        if (globalThis.AdmSubtitles) {
          const subRes = globalThis.AdmSubtitles.extractSubtitlesFromSiteRule(rule, ev.data.url, ev.data.text, { timedtextContext: latestTimedtextContext });
          if (subRes.tracks.length > 0) {
            const replaceProto = subRes.protocol === "bilibili_bcc" || subRes.protocol === "youtube_timedtext" ? subRes.protocol : null;
            reportSniffedSubtitles(subRes.tracks, subRes.translationLanguages, replaceProto, subRes.cid);
          }
        }
      }
      scheduleCaptureEnrich();
    }
  });

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (msg?.kind === "site_rules_updated") {
      syncSiteRules(
        msg.siteRules, msg.mediaAutoBestQuality, msg.forceCaptureHotkey,
        msg.bypassCaptureHotkey, msg.mediaPanel, msg.subtitlePreferences, msg.captureRules
      );
    } else if (msg?.kind === "tab_media_detected" && msg.entry) {
      window.__adm_floating_bar__?.addMedia(msg.entry);
    } else if (msg?.kind === "tab_media_enriched") {
      window.__adm_floating_bar__?.applyEnrichment?.(msg);
    } else if (msg?.kind === "tab_subtitles_detected" && msg.state) {
      window.__adm_floating_bar__?.setSubtitles?.(msg.state);
    } else if (msg?.kind === "collect_page_links") {
      sendResponse({
        links: collectDomLinks(msg.scope || "all"),
        pageUrl: location.href,
        pageTitle: extractPageTitle(),
      });
      return false;
    } else if (msg?.kind === "adm_toast" && msg.message) {
      window.__adm_selection_bubble__?.showToast(msg.message, !!msg.isError);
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
