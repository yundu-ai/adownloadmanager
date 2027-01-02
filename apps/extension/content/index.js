// Content Script: injects MAIN-world sniffer, applies host Site Rules & MediaPanelSettings,
// inspects direct DOM <video>/<audio>/<track> elements, powers the Shadow DOM floating bar,
// collects links for bulk capture, and handles customizable dual hotkeys.
;(() => {
  if (window.__adm_cs_init__) return
  window.__adm_cs_init__ = true

  const MAX_REPORTED_URLS = 256
  const MAX_SELECTION_SCAN_NODES = 4000
  const MAX_SELECTION_TEXT_SCAN = 200_000
  const LINK_SELECTOR = "a[href], video[src], video source[src], audio[src], audio source[src], img[src]"

  let matchedRules = []
  let forceCaptureHotkey = "Alt+Shift"
  let bypassCaptureHotkey = "Alt"
  let needsPlainKeyTracking = false
  let mediaPanelSettings = globalThis.AdmMediaFilter
    ? globalThis.AdmMediaFilter.normalizeMediaPanelSettings(null)
    : null
  let currentModifierMode = "normal"
  let domScanTimer = null
  let lastDomTracksSig = ""
  let lastSubtitlePayloadSig = ""
  let lastSpaRouteKey = computeSpaRouteKey(location.href)
  const reportedDomUrls = new Set()
  const reportedMediaSigs = new Map()
  const seenTabMediaUrls = new Set()
  const heldKeys = new Set()
  let latestTimedtextContext = null
  const tabSubtitleState = { tracks: [], translationLanguages: [] }
  const liveVideos = document.getElementsByTagName("video")
  const liveAudios = document.getElementsByTagName("audio")
  const liveTracks = document.getElementsByTagName("track")
  const captureEnricher = globalThis.AdmEnrichmentView?.createCaptureEnrichCoordinator?.(extractPageTitle) || null
  if (captureEnricher) window.__adm_capture_enricher__ = captureEnricher

  function computeSpaRouteKey(rawUrl) {
    try {
      const u = new URL(String(rawUrl || ""))
      u.hash = ""
      u.searchParams.delete("modal_id")
      return `${u.origin}${u.pathname}${u.search}`
    } catch {
      return String(rawUrl || "").split("#")[0]
    }
  }

  function handlePossibleSpaNavigation() {
    const nextKey = computeSpaRouteKey(location.href)
    if (nextKey === lastSpaRouteKey) return
    lastSpaRouteKey = nextKey
    syncBrowserActions()
    lastDomTracksSig = ""
    lastSubtitlePayloadSig = ""
    reportedDomUrls.clear()
    tabSubtitleState.tracks = []
    tabSubtitleState.translationLanguages = []
    latestTimedtextContext = null
    window.__adm_floating_bar__?.setSubtitles?.({
      tracks: [],
      translationLanguages: [],
      timedtextContext: null,
      pageUrl: location.href,
      pageTitle: extractPageTitle(),
    })
    scheduleDomMediaScan()
    captureEnricher?.schedule?.(true)
  }

  function addBoundedSet(set, val, limit) {
    if (set.has(val)) return false
    set.add(val)
    if (set.size > limit) set.delete(set.values().next().value)
    return true
  }

  function updatePlainKeyTrackingFlag() {
    if (!globalThis.AdmBulk?.parseHotkeyCombo) {
      needsPlainKeyTracking = false
      return
    }
    const f = globalThis.AdmBulk.parseHotkeyCombo(forceCaptureHotkey, "Alt+Shift")
    const b = globalThis.AdmBulk.parseHotkeyCombo(bypassCaptureHotkey, "Alt")
    needsPlainKeyTracking = Boolean(
      (f && !f.disabled && f.key && !f.alt && !f.shift && !f.ctrl && !f.meta) ||
      (b && !b.disabled && b.key && !b.alt && !b.shift && !b.ctrl && !b.meta),
    )
  }

  // Inject MAIN-world MSE binder & media sniffer at document_start
  try {
    for (const rel of ["content/mse_hook.js", "content/document.js"]) {
      const s = document.createElement("script")
      s.src = chrome.runtime.getURL(rel)
      s.onload = () => {
        s.remove()
        if (rel === "content/document.js") pushRulesToMainWorld()
      }
      ;(document.head || document.documentElement).appendChild(s)
    }
  } catch {}

  function pushRulesToMainWorld() {
    try {
      window.postMessage(
        {
          channel: "__ADM_SITE_RULES__",
          rules: matchedRules,
          captureRules: captureEnricher?.getRules() || [],
          mediaPanel: mediaPanelSettings,
        },
        "*",
      )
    } catch {}
  }

  function extractPageTitle() {
    for (const rule of [...(captureEnricher?.getRules() || []), ...matchedRules]) {
      if (rule.title_selector) {
        try {
          const el = document.querySelector(rule.title_selector)
          const txt = el?.getAttribute?.("content") || el?.textContent || ""
          if (txt.trim()) return txt.trim()
        } catch {}
      }
    }
    const ogTitle = document.head?.querySelector('meta[property="og:title"]')?.getAttribute("content") || ""
    return (ogTitle || document.title || "").trim()
  }

  function reportSniffedMedia(entryInput, bypassFilter = false) {
    if (!entryInput || !entryInput.mediaUrl) return
    if (browserActions.some((a) => a.local_video)) return
    let mediaUrl = entryInput.mediaUrl
    let mediaKind = entryInput.mediaKind || ""
    let isDrmHint = !!entryInput.isDrmHint
    const hasExplicitLiveHint = typeof entryInput.isLive === "boolean"
    let isLive = hasExplicitLiveHint ? entryInput.isLive : false
    let sizeBytes = typeof entryInput.sizeBytes === "number" ? entryInput.sizeBytes : null
    const rawDuration = Number(entryInput.durationSeconds)
    let durationSeconds = Number.isFinite(rawDuration) && rawDuration > 0 ? rawDuration : null
    const mime = entryInput.mime || entryInput.contentType || null
    let label = entryInput.label || null
    let trackMeta = null

    if (!bypassFilter && globalThis.AdmMediaFilter) {
      const classified = globalThis.AdmStreamPairing
        ? globalThis.AdmStreamPairing.classifySniffedCandidate(
            mediaUrl,
            mime || "",
            entryInput.preview || "",
            mediaPanelSettings,
            sizeBytes,
            globalThis.AdmMediaFilter,
          )
        : globalThis.AdmMediaFilter.classifyMediaWithSettings(
            mediaUrl,
            mime || "",
            entryInput.preview || "",
            mediaPanelSettings,
            sizeBytes,
          )
      if (!classified) return
      mediaUrl = classified.mediaUrl || mediaUrl
      mediaKind = classified.kind
      isDrmHint = isDrmHint || classified.isDrmHint
      // The page-world sniffer receives the full manifest head; the preview forwarded here is truncated.
      if (!hasExplicitLiveHint) isLive = isLive || classified.isLive
      if (sizeBytes == null && classified.sizeBytes != null) sizeBytes = classified.sizeBytes
      trackMeta = classified.trackMeta || null
      if (!label && trackMeta?.label) label = trackMeta.label
    }
    if (!mediaKind) return

    const sig = `${mediaKind}|${sizeBytes ?? ""}|${durationSeconds ?? ""}|${isLive ? 1 : 0}|${hasExplicitLiveHint ? 1 : 0}|${isDrmHint ? 1 : 0}|${label || ""}`
    const prevSig = reportedMediaSigs.get(mediaUrl)
    if (prevSig === sig) return
    reportedMediaSigs.set(mediaUrl, sig)
    if (reportedMediaSigs.size > MAX_REPORTED_URLS) {
      reportedMediaSigs.delete(reportedMediaSigs.keys().next().value)
    }
    addBoundedSet(seenTabMediaUrls, mediaUrl, MAX_REPORTED_URLS)

    const entry = {
      mediaUrl,
      pluginId: entryInput.pluginId,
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
      isLiveReliable: hasExplicitLiveHint,
      durationSeconds,
      sizeBytes,
    }
    window.__adm_floating_bar__?.addMedia(entry)
    chrome.runtime.sendMessage({ kind: "media_sniffed", ...entry }).catch(() => {})
    captureEnricher?.markTargetAndSchedule()
  }

  function reportSniffedSubtitles(tracks, translationLanguages, replaceProtocol, replaceCid) {
    if (!globalThis.AdmSubtitles) return
    tabSubtitleState.tracks = globalThis.AdmSubtitles.mergeAndDeduplicateSubtitles(
      tabSubtitleState.tracks,
      tracks || [],
      { replaceProtocol, replaceCid },
    )
    if (Array.isArray(translationLanguages) && translationLanguages.length > 0) {
      tabSubtitleState.translationLanguages = translationLanguages
    }
    const sig = `${tabSubtitleState.tracks.map((t) => `${t.protocol}:${t.url}`).join("\n")}|${tabSubtitleState.translationLanguages.length}|${latestTimedtextContext?.pot || ""}`
    if (sig === lastSubtitlePayloadSig) return
    lastSubtitlePayloadSig = sig
    const payload = {
      kind: "subtitles_sniffed",
      tracks: tabSubtitleState.tracks,
      translationLanguages: tabSubtitleState.translationLanguages,
      timedtextContext: latestTimedtextContext,
      replaceProtocol: replaceProtocol || null,
      replaceCid: replaceCid || null,
      pageUrl: location.href,
      pageTitle: extractPageTitle(),
    }
    window.__adm_floating_bar__?.setSubtitles?.(payload)
    chrome.runtime.sendMessage(payload).catch(() => {})
    captureEnricher?.markTargetAndSchedule()
  }

  function scanDomMedia() {
    if (liveVideos.length === 0 && liveAudios.length === 0 && liveTracks.length === 0) return
    if (globalThis.AdmSubtitles && liveTracks.length > 0) {
      const descriptors = []
      let sig = ""
      for (let i = 0; i < liveTracks.length; i++) {
        const el = liveTracks[i]
        const src = el.getAttribute("src")
        if (!src) continue
        const parentTag = el.parentElement?.tagName
        if (parentTag !== "VIDEO" && parentTag !== "AUDIO") continue
        const srclang = el.getAttribute("srclang") || ""
        const label = el.getAttribute("label") || ""
        const kind = el.getAttribute("kind") || "subtitles"
        const isDef = el.hasAttribute("default")
        sig += `${src}\0${srclang}\0${label}\0${kind}\n`
        descriptors.push({ src, srclang, label, kind, default: isDef })
      }
      if (descriptors.length > 0 && sig !== lastDomTracksSig) {
        lastDomTracksSig = sig
        const subTracks = globalThis.AdmSubtitles.extractDomTrackSubtitles(descriptors, location.href)
        if (subTracks.length > 0) reportSniffedSubtitles(subTracks, [], null, null)
      }
    }
    if (!globalThis.AdmPanelModel || !document?.querySelectorAll) return
    const found = globalThis.AdmPanelModel.collectDomMediaElements(
      document,
      location.href,
      extractPageTitle(),
      mediaPanelSettings,
    )
    for (const item of found) {
      if (!addBoundedSet(reportedDomUrls, item.mediaUrl, MAX_REPORTED_URLS)) continue
      reportSniffedMedia(item, true)
    }
  }

  function scheduleDomMediaScan() {
    if (domScanTimer) return
    domScanTimer = setTimeout(() => {
      domScanTimer = null
      scanDomMedia()
    }, 600)
  }

  function syncSiteRules(allRules, autoBest, forceHotkey, bypassHotkey, mediaPanel, subtitlePreferences, captureRules) {
    if (globalThis.AdmRules) {
      matchedRules = globalThis.AdmRules.matchSiteRulesForHost(location.hostname, allRules || [])
    }
    if (typeof autoBest === "boolean") {
      window.__adm_floating_bar__?.setAutoBestQuality(autoBest)
    }
    if (subtitlePreferences) {
      window.__adm_floating_bar__?.setSubtitlePreferences?.(subtitlePreferences)
    }
    if (typeof forceHotkey === "string" && forceHotkey.trim()) {
      forceCaptureHotkey = forceHotkey.trim()
    }
    if (typeof bypassHotkey === "string" && bypassHotkey.trim()) {
      bypassCaptureHotkey = bypassHotkey.trim()
    }
    updatePlainKeyTrackingFlag()
    if (mediaPanel !== undefined && globalThis.AdmMediaFilter) {
      mediaPanelSettings = globalThis.AdmMediaFilter.normalizeMediaPanelSettings(mediaPanel)
      window.__adm_floating_bar__?.setMediaPanelSettings(mediaPanelSettings)
      window.__adm_selection_bubble__?.setMediaPanelSettings(mediaPanelSettings)
      reportedDomUrls.clear()
      reportedMediaSigs.clear()
      scheduleDomMediaScan()
    }
    captureEnricher?.syncRules(captureRules, allRules, matchedRules)
    syncBrowserActions()
    pushRulesToMainWorld()
  }

  let browserActions = []
  function syncBrowserActions() {
    if (!globalThis.AdmBrowserActions) return
    const rules = captureEnricher?.getRules() || []
    const panel = window.__adm_floating_bar__
    if (AdmBrowserActions.prune(panel?.mediaItems, rules)) {
      panel.updateTrackingState()
      panel.scheduleRefreshPosition()
      if (panel.menuOpen) panel.scheduleMenuRender()
    }
    browserActions = AdmBrowserActions.select(rules, location.href)
    globalThis.AdmLocalVideo?.sync(browserActions.find((a) => a.local_video)?.local_video)
    if (browserActions.length) emitActions([...liveVideos].find((v) => !v.paused && !v.ended))
  }

  function emitActions(video) {
    for (const action of browserActions) {
      try {
        const page = AdmBrowserActions.page(action, location.href, video)
        if (page) reportSniffedMedia({ pluginId: action.pluginId, mediaUrl: page.url, mediaKind: "ytdlp", label: page.label,
          mime: "application/x-adm-ytdlp" })
        if (AdmBrowserActions.media([action], video?.currentSrc, true)) {
          reportSniffedMedia({ pluginId: action.pluginId, mediaUrl: video.currentSrc, mediaKind: "mp4", mime: "video/mp4" })
        }
      } catch {}
    }
  }
  document.addEventListener("playing", ({ target }) => {
    if (target.tagName === "VIDEO" && browserActions.length) emitActions(target)
  }, true)

  function pushElementLink(el, raw) {
    const tag = el.tagName
    if (tag === "A") {
      raw.push({ href: el.getAttribute("href"), text: el.textContent || "", kind: "link" })
    } else if (tag === "IMG") {
      raw.push({ href: el.getAttribute("src"), text: el.getAttribute("alt") || "", kind: "image" })
    } else if (tag === "VIDEO") {
      raw.push({ href: el.getAttribute("src"), text: "", kind: "video" })
    } else if (tag === "AUDIO") {
      raw.push({ href: el.getAttribute("src"), text: "", kind: "audio" })
    } else if (tag === "SOURCE") {
      const parentTag = el.parentElement?.tagName
      if (parentTag === "VIDEO" || parentTag === "AUDIO") {
        raw.push({ href: el.getAttribute("src"), text: "", kind: parentTag === "VIDEO" ? "video" : "audio" })
      }
    }
  }

  function collectDomLinks(scope) {
    const raw = []
    if (scope === "selection") {
      const sel = window.getSelection()
      if (sel && !sel.isCollapsed && sel.rangeCount > 0) {
        const visitedEls = new Set()
        for (let i = 0; i < sel.rangeCount; i++) {
          const range = sel.getRangeAt(i)
          const ancestor = range.commonAncestorContainer
          const anchorWrap = (ancestor.nodeType === 1 ? ancestor : ancestor.parentElement)?.closest?.("a[href]")
          if (anchorWrap && !visitedEls.has(anchorWrap)) {
            visitedEls.add(anchorWrap)
            pushElementLink(anchorWrap, raw)
          }
          if (ancestor.nodeType === 1 && typeof ancestor.querySelectorAll === "function") {
            const candidates = ancestor.querySelectorAll(LINK_SELECTOR)
            const limit = Math.min(candidates.length, MAX_SELECTION_SCAN_NODES)
            for (let j = 0; j < limit; j++) {
              const el = candidates[j]
              if (visitedEls.has(el)) continue
              try {
                if (!range.intersectsNode(el)) continue
              } catch {
                continue
              }
              visitedEls.add(el)
              pushElementLink(el, raw)
            }
          }
        }
        const text = (sel.toString() || "").slice(0, MAX_SELECTION_TEXT_SCAN)
        if (text.includes("http://") || text.includes("https://") || /https?:\/\//i.test(text)) {
          for (const m of text.matchAll(/https?:\/\/[^\s"'<>()]+/gi)) {
            raw.push({ href: m[0], text: "", kind: "link" })
          }
        }
      }
    } else if (document?.querySelectorAll) {
      for (const el of document.querySelectorAll(LINK_SELECTOR)) {
        pushElementLink(el, raw)
      }
    }

    return globalThis.AdmBulk ? globalThis.AdmBulk.extractLinksFromEntries(raw, location.href) : []
  }

  window.__adm_collect_dom_links__ = collectDomLinks
  window.__adm_extract_page_title__ = extractPageTitle

  chrome.runtime
    .sendMessage({ kind: "get_site_rules" })
    .then((resp) => {
      if (resp) {
        syncSiteRules(
          resp.siteRules,
          resp.mediaAutoBestQuality,
          resp.forceCaptureHotkey,
          resp.bypassCaptureHotkey,
          resp.mediaPanel,
          resp.subtitlePreferences,
          resp.captureRules,
        )
      }
    })
    .catch(() => {})

  function mutationMayAddMedia(mutations) {
    if (liveVideos.length === 0 && liveAudios.length === 0 && liveTracks.length === 0) return false
    for (let i = 0; i < mutations.length; i++) {
      const added = mutations[i].addedNodes
      for (let j = 0; j < added.length; j++) {
        const n = added[j]
        if (n.nodeType !== 1) continue
        const tag = n.tagName
        if (tag === "VIDEO" || tag === "AUDIO" || tag === "SOURCE" || tag === "TRACK") return true
        if (n.childElementCount > 0 && n.querySelector?.("video, audio, source, track")) return true
      }
    }
    return false
  }

  function startDomWatcher() {
    scanDomMedia()
    if (document.body && typeof MutationObserver === "function") {
      const mo = new MutationObserver((mutations) => {
        if (!domScanTimer && mutationMayAddMedia(mutations)) {
          scheduleDomMediaScan()
        }
      })
      mo.observe(document.body, { childList: true, subtree: true })
    }
  }
  document.addEventListener(
    "play",
    () => {
      handlePossibleSpaNavigation()
      captureEnricher?.schedule(true)
    },
    true,
  )
  window.addEventListener("popstate", handlePossibleSpaNavigation)
  window.addEventListener("hashchange", handlePossibleSpaNavigation)
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", startDomWatcher, { once: true })
  } else {
    startDomWatcher()
  }

  window.addEventListener("message", (ev) => {
    if (ev.source !== window || !ev.data) return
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
        false,
      )
    } else if (ev.data.channel === "__ADM_TIMEDTEXT_CONTEXT__" && globalThis.AdmSubtitles) {
      const ctx = globalThis.AdmSubtitles.captureTimedtextContext(ev.data.url)
      if (ctx) {
        latestTimedtextContext = ctx
        const refreshed = tabSubtitleState.tracks.map((t) =>
          t.protocol === "youtube_timedtext"
            ? { ...t, url: globalThis.AdmSubtitles.attachTimedtextContext(t.url, ctx, t.target_language) }
            : t,
        )
        if (refreshed.length > 0) reportSniffedSubtitles(refreshed, [], "youtube_timedtext", null)
      }
    } else if (ev.data.channel === "__ADM_SUBTITLE_SNIFF__" && globalThis.AdmSubtitles) {
      const classified = globalThis.AdmSubtitles.classifySubtitleResponse(
        ev.data.url,
        ev.data.contentType || "",
        ev.data.preview || "",
      )
      if (classified) {
        reportSniffedSubtitles(
          [
            {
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
            },
          ],
          [],
          null,
          null,
        )
      }
    } else if (ev.data.channel === "__ADM_SUBTITLE_PLAYER_DATA__" && globalThis.AdmSubtitles) {
      if (ev.data.protocol === "youtube_timedtext" && ev.data.data) {
        const yt = globalThis.AdmSubtitles.extractYouTubeTracks(ev.data.data, latestTimedtextContext)
        if (yt.tracks.length > 0) {
          reportSniffedSubtitles(yt.tracks, yt.translationLanguages, "youtube_timedtext", null)
        }
      }
    } else if (ev.data.channel === "__ADM_BLOB_BINDING__" && ev.data.blobUrl && ev.data.mediaUrl) {
      window.__adm_floating_bar__?.bindBlobMedia?.(ev.data.blobUrl, ev.data.mediaUrl, ev.data.mime)
      chrome.runtime
        .sendMessage({
          kind: "media_blob_bound",
          blobUrl: ev.data.blobUrl,
          mediaUrl: ev.data.mediaUrl,
          mime: ev.data.mime || "",
        })
        .catch(() => {})
    } else if (ev.data.channel === "__ADM_CAPTURE_SNAPSHOT__" && ev.data.globals) {
      captureEnricher?.onGlobalsSnapshot(ev.data.globals)
    } else if (ev.data.channel === "__ADM_RULE_INSPECT__" && globalThis.AdmRules) {
      captureEnricher?.onRuleResponse(ev.data.url, ev.data.text)
      for (const rule of captureEnricher?.getInspectRules(matchedRules) || matchedRules) {
        const extracted = globalThis.AdmRules.extractMediaFromSiteRule(rule, ev.data.url, ev.data.text)
        for (const item of extracted) {
          reportSniffedMedia({ mediaUrl: item.mediaUrl, mediaKind: item.mediaKind, isDrmHint: false }, true)
        }
        if (globalThis.AdmSubtitles) {
          const subRes = globalThis.AdmSubtitles.extractSubtitlesFromSiteRule(rule, ev.data.url, ev.data.text, {
            timedtextContext: latestTimedtextContext,
          })
          if (subRes.tracks.length > 0) {
            const replaceProto =
              subRes.protocol === "bilibili_bcc" || subRes.protocol === "youtube_timedtext" ? subRes.protocol : null
            reportSniffedSubtitles(subRes.tracks, subRes.translationLanguages, replaceProto, subRes.cid)
          }
        }
      }
    }
  })

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (msg?.kind === "site_rules_updated") {
      syncSiteRules(
        msg.siteRules,
        msg.mediaAutoBestQuality,
        msg.forceCaptureHotkey,
        msg.bypassCaptureHotkey,
        msg.mediaPanel,
        msg.subtitlePreferences,
        msg.captureRules,
      )
    } else if (msg?.kind === "tab_media_detected" && msg.entry) {
      window.__adm_floating_bar__?.addMedia(msg.entry)
      const isNewToTab = addBoundedSet(seenTabMediaUrls, msg.entry.mediaUrl, MAX_REPORTED_URLS)
      if (isNewToTab && !msg.entry.enrichedFilename && !msg.entry.enrichedTitle) {
        captureEnricher?.markTargetAndSchedule()
      }
    } else if (msg?.kind === "tab_media_enriched") {
      window.__adm_floating_bar__?.applyEnrichment?.(msg)
    } else if (msg?.kind === "tab_subtitles_detected" && msg.state) {
      window.__adm_floating_bar__?.setSubtitles?.(msg.state)
    } else if (msg?.kind === "collect_page_links") {
      sendResponse({
        links: collectDomLinks(msg.scope || "all"),
        pageUrl: location.href,
        pageTitle: extractPageTitle(),
      })
      return false
    } else if (msg?.kind === "adm_toast" && msg.message) {
      window.__adm_selection_bubble__?.showToast(msg.message, !!msg.isError)
      return false
    }
    return false
  })

  // Cross-platform dual hotkey tracking (customizable force & bypass combos, including Ins/Del keys)
  function computeHotkeyMode(ev) {
    if (!needsPlainKeyTracking && !ev?.altKey && !ev?.shiftKey && !ev?.ctrlKey && !ev?.metaKey) {
      return "normal"
    }
    const state = {
      altKey: !!ev?.altKey,
      shiftKey: !!ev?.shiftKey,
      ctrlKey: !!ev?.ctrlKey,
      metaKey: !!ev?.metaKey,
      key: ev?.key || null,
      pressedKeys: heldKeys,
    }
    return globalThis.AdmBulk
      ? globalThis.AdmBulk.evaluateModifierHotkeys(state, forceCaptureHotkey, bypassCaptureHotkey)
      : state.altKey
        ? "suppress"
        : "normal"
  }

  function syncModifiers(ev) {
    const mode = computeHotkeyMode(ev)
    if (mode !== currentModifierMode) {
      currentModifierMode = mode
      chrome.runtime
        .sendMessage({
          kind: "modifier_state",
          mode,
          suppressed: mode === "suppress",
          forced: mode === "force",
        })
        .catch(() => {})
    }
  }
  window.addEventListener(
    "keydown",
    (ev) => {
      if (needsPlainKeyTracking || ev.altKey || ev.shiftKey || ev.ctrlKey || ev.metaKey || heldKeys.size > 0) {
        const nk = globalThis.AdmBulk?.normalizeHotkeyKey?.(ev.key)
        if (nk) heldKeys.add(nk)
        syncModifiers(ev)
      }
    },
    true,
  )
  window.addEventListener(
    "keyup",
    (ev) => {
      if (
        needsPlainKeyTracking ||
        currentModifierMode !== "normal" ||
        heldKeys.size > 0 ||
        ev.altKey ||
        ev.shiftKey ||
        ev.ctrlKey ||
        ev.metaKey
      ) {
        const nk = globalThis.AdmBulk?.normalizeHotkeyKey?.(ev.key)
        if (nk) heldKeys.delete(nk)
        syncModifiers({
          altKey: ev.altKey,
          shiftKey: ev.shiftKey,
          ctrlKey: ev.ctrlKey,
          metaKey: ev.metaKey,
        })
      }
    },
    true,
  )
  window.addEventListener("blur", () => {
    heldKeys.clear()
    syncModifiers({ altKey: false, shiftKey: false, ctrlKey: false, metaKey: false })
  })

  // Force-capture click interception when holding configured force hotkey (default Alt+Shift / Option+Shift)
  document.addEventListener(
    "click",
    (e) => {
      const mode = computeHotkeyMode(e)
      if (mode !== "force") return
      const anchor = e.target?.closest?.("a[href]")
      if (!anchor) return
      let resolved
      try {
        resolved = new URL(anchor.getAttribute("href"), location.href).toString()
      } catch {
        return
      }
      if (!/^(https?|ftps?):\/\//i.test(resolved)) return
      e.preventDefault()
      e.stopPropagation()
      chrome.runtime
        .sendMessage({
          kind: "force_capture_link",
          url: resolved,
          referer: location.href,
        })
        .catch(() => {})
    },
    true,
  )
})()
