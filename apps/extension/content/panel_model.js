// Pure-JS floating panel & multi-stream view-model helpers shared across shadow_panel, content, popup, and tests.
;(function (root) {
  function getMediaFilterApi() {
    if (root.AdmMediaFilter) return root.AdmMediaFilter
    if (typeof require === "function") {
      try {
        return require("../media/filter.js")
      } catch {}
    }
    return null
  }

  function getRulesApi() {
    if (root.AdmRules) return root.AdmRules
    if (typeof require === "function") {
      try {
        return require("../media/rules_engine.js")
      } catch {}
    }
    return null
  }

  function formatBytesShort(bytes) {
    if (!bytes || bytes <= 0) return ""
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
    if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`
    return `${bytes} B`
  }

  function extractHostForExclusion(pageUrl) {
    try {
      const u = new URL(String(pageUrl || ""))
      if (!/^https?:$/i.test(u.protocol)) return null
      const host = u.hostname.trim().toLowerCase()
      return host || null
    } catch {
      return null
    }
  }

  function shouldShowPanel({ pageUrl, mediaPanelSettings, hiddenForSession, hasTargetElement, mediaCount }) {
    if (hiddenForSession || !hasTargetElement || !mediaCount || mediaCount <= 0) return false
    const filterApi = getMediaFilterApi()
    if (filterApi && filterApi.isPanelExcludedPage(pageUrl, mediaPanelSettings)) {
      return false
    }
    return true
  }

  function isElementPlaying(el) {
    if (!el) return false
    return el.paused === false && el.ended !== true && (el.readyState == null || el.readyState > 0)
  }

  function pickTargetMediaElement(elements, viewport, mediaPanelSettings, fullscreenElement = null) {
    if (fullscreenElement) return null
    const captureAudio = mediaPanelSettings?.capture_audio_players !== false
    const vw = Number(viewport?.width) || 1920
    const vh = Number(viewport?.height) || 1080

    let best = null
    let bestPlaying = false
    let bestArea = 0

    for (const el of elements || []) {
      if (!el || typeof el.getBoundingClientRect !== "function") continue
      const tag = String(el.tagName || "").toLowerCase()
      const isVideo = tag === "video"
      const isAudio = tag === "audio"
      if (!isVideo && !(isAudio && captureAudio)) continue

      const rect = el.getBoundingClientRect()
      if (!rect) continue
      if (isVideo && (rect.width < 160 || rect.height < 90)) continue
      if (isAudio && (rect.width < 60 || rect.height < 24)) continue
      if (rect.bottom <= 0 || rect.top >= vh || rect.right <= 0 || rect.left >= vw) continue

      const playing = isElementPlaying(el)
      const area = rect.width * rect.height
      if (!best || (playing && !bestPlaying) || (playing === bestPlaying && area > bestArea)) {
        best = el
        bestPlaying = playing
        bestArea = area
      }
    }
    return best
  }

  function resolveHttpUrl(rawSrc, baseUrl) {
    const src = String(rawSrc || "").trim()
    if (!src || /^(blob|data|javascript|about):/i.test(src)) return null
    try {
      const resolved = new URL(src, baseUrl).toString()
      return /^https?:\/\//i.test(resolved) ? resolved : null
    } catch {
      return null
    }
  }

  function collectDomMediaElements(doc, pageUrl, pageTitle, mediaPanelSettings) {
    const filterApi = getMediaFilterApi()
    if (!doc?.querySelectorAll || !filterApi) return []
    const cfg = filterApi.normalizeMediaPanelSettings(mediaPanelSettings)
    const seen = new Set()
    const out = []

    function tryPush(rawSrc, mimeHint, label) {
      const resolved = resolveHttpUrl(rawSrc, pageUrl)
      if (!resolved || seen.has(resolved)) return
      const classified = filterApi.classifyMediaWithSettings(resolved, mimeHint || "", "", cfg, null)
      if (!classified) return
      seen.add(resolved)
      out.push({
        mediaUrl: resolved,
        mediaKind: classified.kind,
        category: classified.category,
        mime: mimeHint || null,
        pageUrl: pageUrl || "",
        pageTitle: pageTitle || "",
        label: label ? String(label).trim() : null,
        isDrmHint: false,
        isLive: false,
        sizeBytes: null,
      })
    }

    for (const el of doc.querySelectorAll("video[src], video source[src]")) {
      tryPush(el.getAttribute?.("src"), el.getAttribute?.("type") || "", el.getAttribute?.("label") || "")
    }
    if (cfg.capture_audio_players !== false) {
      for (const el of doc.querySelectorAll("audio[src], audio source[src]")) {
        tryPush(el.getAttribute?.("src"), el.getAttribute?.("type") || "", el.getAttribute?.("label") || "")
      }
    }
    for (const el of doc.querySelectorAll("track[src]")) {
      const trackKind = String(el.getAttribute?.("kind") || "subtitles").toLowerCase()
      if (trackKind && trackKind !== "subtitles" && trackKind !== "captions") continue
      const src = el.getAttribute?.("src")
      const label = el.getAttribute?.("label") || el.getAttribute?.("srclang") || ""
      const ext = filterApi.extractUrlExtension(src || "")
      const fallbackMime = ext === "srt" ? "application/x-subrip" : "text/vtt"
      tryPush(src, fallbackMime, label)
    }

    return out
  }

  function categoryRank(entry, filterApi) {
    const k = String(entry?.mediaKind || "").toLowerCase()
    if (entry?.isLive) return 0
    if (filterApi?.isManifestKind(k)) return 1
    if (filterApi?.isSubtitleKind(k)) return 4
    if (filterApi?.isAudioKind(k, entry?.mime)) return 3
    return 2
  }

  function buildStreamSelectorItems(entries) {
    const filterApi = getMediaFilterApi()
    const list = Array.from(entries || []).filter((e) => e && e.mediaUrl)
    list.sort(
      (a, b) =>
        (a.preferredRank ?? Number.MAX_SAFE_INTEGER) - (b.preferredRank ?? Number.MAX_SAFE_INTEGER) ||
        categoryRank(a, filterApi) - categoryRank(b, filterApi),
    )

    return list.map((entry) => {
      const kindUpper = String(entry.mediaKind || "MEDIA").toUpperCase()
      const sizeLabel = formatBytesShort(entry.sizeBytes)
      const isManifest = filterApi ? filterApi.isManifestKind(entry.mediaKind) : false
      const isSubtitle = filterApi ? filterApi.isSubtitleKind(entry.mediaKind) : false
      const isAudio = filterApi ? filterApi.isAudioKind(entry.mediaKind, entry.mime) : false
      const category = isManifest ? "stream" : isSubtitle ? "subtitle" : isAudio ? "audio" : "video"
      const badge = entry.isLive ? `LIVE · ${kindUpper}` : kindUpper
      const pairedSuffix = entry.pairedAudioUrl ? "+音轨" : ""
      const detail = [entry.label || sizeLabel || "", pairedSuffix].filter(Boolean).join(" ")
      const shortLabel = detail ? `${badge} · ${detail}` : badge

      return {
        mediaUrl: entry.mediaUrl,
        mediaKind: entry.mediaKind,
        category,
        badge,
        shortLabel,
        sizeBytes: entry.sizeBytes ?? null,
        sizeLabel,
        isLive: !!entry.isLive,
        isDrmHint: !!entry.isDrmHint,
        entry,
      }
    })
  }

  function buildPanelMenuModel(probeResult, entry) {
    const filterApi = getMediaFilterApi()
    const rulesApi = getRulesApi()
    const mediaUrl = entry?.mediaUrl || probeResult?.manifest_url || ""
    const kind = String(entry?.mediaKind || "").toLowerCase()
    const isManifest = filterApi ? filterApi.isManifestKind(kind) : kind === "hls" || kind === "dash"

    if (!isManifest) {
      const filename = filterApi
        ? filterApi.buildMediaFilename(entry, entry?.enrichedFilename || entry?.filename || entry?.pageTitle || "")
        : entry?.enrichedFilename || entry?.filename || entry?.pageTitle || "media"
      const sizeLabel = formatBytesShort(entry?.sizeBytes)
      const sizePart = sizeLabel ? ` (${sizeLabel})` : ""
      const tag = String(kind || "FILE").toUpperCase()
      const labelPart = entry?.label ? ` · ${entry.label}` : ""
      const pairedUrl = entry?.pairedAudioUrl || null
      if (pairedUrl) {
        const candidates =
          Array.isArray(entry?.candidateAudioTracks) && entry.candidateAudioTracks.length > 0
            ? entry.candidateAudioTracks
            : [{ url: pairedUrl, label: entry?.pairedAudioLabel || "Audio" }]
        const audioTracks = candidates.map((c) => ({ id: c.url, label: c.label }))
        audioTracks.push({ id: "", label: "仅视频（无声） / Video only" })
        return {
          drmProtected: false,
          drmMessage: null,
          isLive: false,
          isStandalone: false,
          isPairedSplit: true,
          downloadKind: "media",
          suggestedTitle: filename,
          audioTracks,
          subtitleTracks: [],
          liveAction: null,
          items: [
            {
              label: `[${tag}${labelPart} · +音轨] ${filename}${sizePart}`,
              manifestUrl: mediaUrl,
              filename,
              selection: { video_id: null, audio_id: null, subtitle_id: null, audio_only: false, audio_url: pairedUrl },
              isLive: false,
              isStandalone: false,
              isPairedSplit: true,
            },
          ],
        }
      }
      return {
        drmProtected: false,
        drmMessage: null,
        isLive: false,
        isStandalone: true,
        downloadKind: "file",
        suggestedTitle: filename,
        audioTracks: [],
        subtitleTracks: [],
        liveAction: null,
        items: [
          {
            label: `[${tag}${labelPart}] ${filename}${sizePart}`,
            manifestUrl: mediaUrl,
            filename,
            selection: null,
            isLive: false,
            isStandalone: true,
          },
        ],
      }
    }

    const base = rulesApi
      ? rulesApi.buildVariantMenuModel(probeResult, entry)
      : {
          drmProtected: !!entry?.isDrmHint,
          drmMessage: entry?.isDrmHint ? "DRM protected" : null,
          suggestedTitle: entry?.pageTitle || "video.mp4",
          audioTracks: [],
          subtitleTracks: [],
          items: [],
        }

    const isLive = Boolean(probeResult?.is_live || entry?.isLive)
    if (base.drmProtected) {
      return {
        ...base,
        isLive,
        isStandalone: false,
        downloadKind: "media",
        liveAction: null,
      }
    }

    if (isLive) {
      const liveAction = {
        label: "🔴 Record Live (录制直播)",
        manifestUrl: probeResult?.manifest_url || mediaUrl,
        selection: null,
        isLive: true,
        isStandalone: false,
      }
      const items =
        probeResult && Array.isArray(probeResult.video_variants) && probeResult.video_variants.length > 0
          ? probeResult.video_variants.map((v) => ({
              label: `🔴 Record Live · ${v.label}`,
              manifestUrl: probeResult.manifest_url || mediaUrl,
              selection: {
                video_id: v.id,
                audio_id: probeResult.audio_tracks?.[0]?.id || null,
                subtitle_id: null,
                audio_only: false,
              },
              isLive: true,
              isStandalone: false,
            }))
          : [liveAction]

      return {
        ...base,
        isLive: true,
        isStandalone: false,
        downloadKind: "media",
        liveAction,
        items,
      }
    }

    return {
      ...base,
      isLive: false,
      isStandalone: false,
      downloadKind: "media",
      liveAction: null,
      items: (base.items || []).map((item) => ({
        ...item,
        isLive: false,
        isStandalone: false,
      })),
    }
  }

  function clampPanelPosition(pos, panelSize, viewport, margin = 8) {
    const pad = Math.max(0, Number(margin) || 8)
    const vw = Math.max(120, Number(viewport?.width) || 1280)
    const vh = Math.max(80, Number(viewport?.height) || 720)
    const pw = Math.max(40, Number(panelSize?.width) || 120)
    const ph = Math.max(24, Number(panelSize?.height) || 32)
    const maxLeft = Math.max(pad, vw - pw - pad)
    const maxTop = Math.max(pad, vh - ph - pad)
    const left = Math.min(Math.max(Number(pos?.left) || pad, pad), maxLeft)
    const top = Math.min(Math.max(Number(pos?.top) || pad, pad), maxTop)
    return { left: Math.round(left), top: Math.round(top) }
  }

  function computeMenuPlacement(barRect, viewport, menuSize = { width: 300, height: 340 }) {
    const vw = Math.max(200, Number(viewport?.width) || 1280)
    const vh = Math.max(120, Number(viewport?.height) || 720)
    const mw = Math.max(160, Number(menuSize?.width) || 300)
    const mh = Math.max(120, Number(menuSize?.height) || 340)
    const top = Number(barRect?.top) || 0
    const bottom = Number(barRect?.bottom) || top + 32
    const left = Number(barRect?.left) || 0
    const right = Number(barRect?.right) || left + 120

    const spaceBelow = vh - bottom - 12
    const spaceAbove = top - 12
    const openUp = spaceBelow < Math.min(mh, 260) && spaceAbove > spaceBelow

    const spaceLeftAligned = vw - left - 12
    const spaceRightAligned = right - 12
    const alignLeft = spaceRightAligned < mw && spaceLeftAligned > spaceRightAligned
    return { openUp, alignLeft }
  }

  const SHADOW_PANEL_STYLES = `
    .adm-wrap { position: relative; display: inline-flex; flex-direction: column; align-items: flex-end; }
    .adm-wrap.align-left { align-items: flex-start; }
    .adm-wrap.open-up { flex-direction: column-reverse; }
    .adm-bar { display: inline-flex; align-items: stretch; border-radius: 6px; overflow: hidden; box-shadow: 0 3px 10px rgba(0,0,0,0.38); border: 1px solid rgba(255,255,255,0.22); user-select: none; touch-action: none; }
    .adm-bar.dragging { cursor: grabbing; opacity: 0.92; box-shadow: 0 8px 24px rgba(0,0,0,0.52); }
    .adm-drag-handle { background: rgba(15, 23, 42, 0.88); color: #94a3b8; border: 0; border-right: 1px solid rgba(255,255,255,0.16); padding: 0 6px; font-size: 12px; cursor: grab; display: inline-flex; align-items: center; line-height: 1; touch-action: none; user-select: none; }
    .adm-drag-handle:hover { background: #0f172a; color: #f8fafc; }
    .adm-bar.dragging .adm-drag-handle, .adm-bar.dragging .adm-btn { cursor: grabbing; }
    .adm-btn { background: linear-gradient(135deg, #2563eb, #1d4ed8); color: #fff; border: 0; padding: 5px 10px; font-size: 12px; font-weight: 600; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
    .adm-btn:hover { background: #1d4ed8; }
    .adm-btn.live { background: linear-gradient(135deg, #dc2626, #b91c1c); }
    .adm-btn.live:hover { background: #991b1b; }
    .adm-btn.drm { background: #475569; color: #cbd5e1; cursor: not-allowed; }
    .adm-hide-btn { background: rgba(15, 23, 42, 0.85); color: #cbd5e1; border: 0; border-left: 1px solid rgba(255,255,255,0.18); padding: 0 7px; font-size: 13px; font-weight: 700; cursor: pointer; line-height: 1; }
    .adm-hide-btn:hover { background: #0f172a; color: #fff; }
    .adm-toast { margin-top: 4px; background: #14532d; color: #dcfce7; border: 1px solid #22c55e; border-radius: 6px; padding: 5px 9px; font-size: 11px; font-weight: 600; box-shadow: 0 4px 12px rgba(0,0,0,0.35); display: none; }
    .adm-wrap.open-up .adm-toast { margin-top: 0; margin-bottom: 4px; }
    .adm-toast.error { background: #7f1d1d; color: #fecaca; border-color: #ef4444; }
    .adm-toast.show { display: block; }
    .adm-menu { margin-top: 4px; min-width: 260px; max-width: 360px; max-height: 340px; overflow-y: auto; background: #0f172a; color: #f8fafc; border: 1px solid #334155; border-radius: 8px; box-shadow: 0 8px 24px rgba(0,0,0,0.48); padding: 7px; display: none; }
    .adm-wrap.open-up .adm-menu { margin-top: 0; margin-bottom: 4px; }
    .adm-menu.open { display: block; }
    .adm-tabs-title { color: #94a3b8; font-size: 10px; text-transform: uppercase; letter-spacing: 0.04em; margin: 0 0 4px 2px; }
    .adm-tabs { display: flex; flex-wrap: wrap; gap: 4px; margin-bottom: 7px; padding-bottom: 6px; border-bottom: 1px solid #1e293b; }
    .adm-tab { background: #1e293b; color: #cbd5e1; border: 1px solid #334155; border-radius: 999px; padding: 3px 8px; font-size: 11px; cursor: pointer; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .adm-tab:hover { border-color: #38bdf8; color: #f8fafc; }
    .adm-tab.active { background: #2563eb; border-color: #60a5fa; color: #fff; font-weight: 600; }
    .adm-tab.live { border-color: #ef4444; color: #fecaca; }
    .adm-tab.live.active { background: #dc2626; border-color: #f87171; color: #fff; }
    .adm-live-banner { display: flex; align-items: center; justify-content: space-between; gap: 6px; background: rgba(185, 28, 28, 0.25); border: 1px solid #dc2626; border-radius: 6px; padding: 5px 8px; margin-bottom: 6px; font-size: 11px; color: #fecaca; font-weight: 600; }
    .adm-item { width: 100%; text-align: left; background: transparent; color: #e2e8f0; border: 0; border-radius: 5px; padding: 6px 8px; font-size: 12px; cursor: pointer; display: block; word-break: break-word; }
    .adm-item:hover { background: #1e293b; color: #38bdf8; }
    .adm-item.live-primary { background: #dc2626; color: #fff; font-weight: 600; margin-bottom: 4px; text-align: center; }
    .adm-item.live-primary:hover { background: #b91c1c; color: #fff; }
    .adm-select { width: 100%; margin-bottom: 5px; background: #1e293b; color: #f8fafc; border: 1px solid #334155; border-radius: 4px; padding: 4px 6px; font-size: 11px; }
    .adm-drm { color: #fca5a5; font-size: 12px; padding: 6px 8px; }
    .adm-status { color: #94a3b8; font-size: 11px; padding: 4px 8px; }
    .adm-footer { margin-top: 6px; padding-top: 6px; border-top: 1px solid #1e293b; display: flex; justify-content: space-between; gap: 6px; }
    .adm-footer-btn { flex: 1; background: #1e293b; color: #94a3b8; border: 1px solid #334155; border-radius: 5px; padding: 4px 6px; font-size: 11px; cursor: pointer; }
    .adm-footer-btn:hover { background: #334155; color: #f8fafc; }
    .adm-footer-btn.danger:hover { background: #7f1d1d; border-color: #ef4444; color: #fecaca; }
  `

  function computeFloatingButtonAppearance(values, subtitleState, t) {
    const subCount = (subtitleState?.tracks || []).length
    const barState = root.AdmSubtitlePanelModel?.computeFloatingBarState(values, subtitleState)
    const allDrm = values.length > 0 && values.every((m) => m.isDrmHint)
    const anyLive = values.some((m) => m.isLive)
    let text
    if (values.length === 0 && subCount > 0) {
      text = barState?.buttonLabel || `💬 字幕 (${subCount})`
    } else if (allDrm && subCount > 0) {
      text = barState?.buttonLabel || `🔒 DRM · 💬 字幕 (${subCount})`
    } else if (allDrm) {
      text = `🔒 ${t("panel_drm_protected", "DRM Protected")}`
    } else if (anyLive) {
      const liveLabel = t("panel_record_live", "Record Live")
      text = values.length > 1 ? `🔴 ${liveLabel} (${values.length})` : `🔴 ${liveLabel}`
    } else {
      text = subCount > 0 ? `⬇ ADM (${values.length} · ${subCount}字幕)` : `⬇ ADM (${values.length})`
    }
    return { allDrm, anyLive, text }
  }

  function appendStreamTabsToMenu(menuEl, selectorItems, activeUrl, t, onSelect) {
    if (!selectorItems || selectorItems.length <= 1) return
    const hdr = document.createElement("div")
    hdr.className = "adm-tabs-title"
    hdr.textContent = `${t("panel_streams_header", "Detected streams & files")} (${selectorItems.length})`
    menuEl.appendChild(hdr)
    const tabs = document.createElement("div")
    tabs.className = "adm-tabs"
    for (const s of selectorItems) {
      const pill = document.createElement("button")
      pill.type = "button"
      pill.className = `adm-tab${s.mediaUrl === activeUrl ? " active" : ""}${s.isLive ? " live" : ""}`
      pill.textContent = s.isLive ? `🔴 ${s.shortLabel}` : s.shortLabel
      pill.title = s.mediaUrl
      pill.addEventListener("click", () => onSelect(s.mediaUrl))
      tabs.appendChild(pill)
    }
    menuEl.appendChild(tabs)
  }

  function appendPanelMenuFooter(menuEl, t, onHideOnce, onHideSite, onResetPosition) {
    const footer = document.createElement("div")
    footer.className = "adm-footer"
    if (typeof onResetPosition === "function") {
      const resetBtn = document.createElement("button")
      resetBtn.type = "button"
      resetBtn.className = "adm-footer-btn"
      resetBtn.textContent = t("panel_reset_pos", "Reset position")
      resetBtn.addEventListener("click", onResetPosition)
      footer.appendChild(resetBtn)
    }
    const hideOnceBtn = document.createElement("button")
    hideOnceBtn.type = "button"
    hideOnceBtn.className = "adm-footer-btn"
    hideOnceBtn.textContent = t("panel_hide_once", "Hide once")
    hideOnceBtn.addEventListener("click", onHideOnce)
    const hideSiteBtn = document.createElement("button")
    hideSiteBtn.type = "button"
    hideSiteBtn.className = "adm-footer-btn danger"
    hideSiteBtn.textContent = t("panel_hide_site", "Never show on this site")
    hideSiteBtn.addEventListener("click", onHideSite)
    footer.appendChild(hideOnceBtn)
    footer.appendChild(hideSiteBtn)
    menuEl.appendChild(footer)
  }

  function appendPopupPairedAudioRow(container, entry, ui, msgFn) {
    if (!entry?.pairedAudioUrl) return
    if (ui.pairedAudioUrl === undefined) ui.pairedAudioUrl = entry.pairedAudioUrl
    const candidates =
      Array.isArray(entry.candidateAudioTracks) && entry.candidateAudioTracks.length > 0
        ? entry.candidateAudioTracks
        : [{ url: entry.pairedAudioUrl, label: entry.pairedAudioLabel || "Audio" }]
    const row = document.createElement("div")
    row.className = "picker"
    const lbl = document.createElement("label")
    lbl.textContent = msgFn("badge_audio_paired", "Paired Audio Track (Lossless Remux)")
    const sel = document.createElement("select")
    for (const c of candidates) {
      const opt = document.createElement("option")
      opt.value = c.url
      opt.textContent = c.label
      sel.appendChild(opt)
    }
    const noneOpt = document.createElement("option")
    noneOpt.value = ""
    noneOpt.textContent = msgFn("opt_video_only", "Video only (no audio)")
    sel.appendChild(noneOpt)
    sel.value = ui.pairedAudioUrl ?? entry.pairedAudioUrl
    sel.onchange = () => {
      ui.pairedAudioUrl = sel.value
    }
    lbl.appendChild(sel)
    row.appendChild(lbl)
    container.appendChild(row)
  }

  function formatDownloadFeedback(resp, isLive, t) {
    if (!resp || resp.ok === false) {
      const raw = String(resp?.error || "")
      const disconnected = /disconnected|not connected|daemon/i.test(raw)
      return {
        isError: true,
        text: disconnected
          ? t("panel_err_disconnected", "ADM is not connected — please launch ADM")
          : raw || t("panel_err_download_failed", "Failed to send download to ADM"),
      }
    }
    if (isLive) return { isError: false, text: `🔴 ${t("panel_live_started", "Live recording started in ADM")}` }
    if (resp.pendingConfirmation)
      return { isError: false, text: `✓ ${t("panel_offer_opened", "Opened download confirmation in ADM")}` }
    if (resp.accepted) return { isError: false, text: `✓ ${t("panel_download_started", "Download started in ADM")}` }
    return { isError: true, text: resp.reason || t("panel_err_download_failed", "Failed to send download to ADM") }
  }

  const enrichViewApi =
    root.AdmEnrichmentView ||
    (typeof require === "function"
      ? (() => {
          try {
            return require("./enrichment_view.js")
          } catch {
            return null
          }
        })()
      : null)
  const api = {
    SHADOW_PANEL_STYLES,
    formatBytesShort,
    extractHostForExclusion,
    shouldShowPanel,
    pickTargetMediaElement,
    collectDomMediaElements,
    buildStreamSelectorItems,
    buildPanelMenuModel: (probeResult, entry) =>
      enrichViewApi
        ? enrichViewApi.decorateMenuModel(buildPanelMenuModel(probeResult, entry), entry)
        : buildPanelMenuModel(probeResult, entry),
    computeFloatingButtonAppearance,
    clampPanelPosition,
    computeMenuPlacement,
    appendStreamTabsToMenu,
    appendPanelMenuFooter,
    appendPopupPairedAudioRow,
    formatDownloadFeedback,
  }

  root.AdmPanelModel = api
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
