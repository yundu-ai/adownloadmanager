// Plugin capture-enrichment UI helpers and content-script coordinator shared by Shadow DOM panel,
// popup UI, panel_model, content/index, and Node tests.
;(function (root) {
  const ENRICHMENT_PANEL_STYLES = ""

  function decorateMenuModel(model, entry) {
    if (!model || typeof model !== "object") return model
    const enrichedName = entry?.enrichedFilename || entry?.filename || null
    if (enrichedName && !model.isStandalone && !model.isPairedSplit) {
      model.suggestedTitle = enrichedName
    }
    model.enrichedTags = Array.isArray(entry?.enrichedTags) ? entry.enrichedTags : []
    return model
  }

  function appendEnrichedHeaderToMenu(containerEl, entry, model = null, t = null) {
    if (!containerEl || !entry) return
    const label = entry.enrichedFilename || entry.enrichedTitle || entry.pageTitle || model?.displayTitle || ""
    const tags = Array.isArray(entry.enrichedTags) ? entry.enrichedTags.filter(Boolean).slice(0, 4) : []
    const meta = []
    if (model?.downloadKind === "media") {
      const liveText = typeof t === "function" ? t("panel_live_badge", "LIVE") : "LIVE"
      const vodText = typeof t === "function" ? t("panel_vod_badge", "点播") : "VOD"
      meta.push(model.isLive ? `🔴 ${liveText}` : `▶ ${vodText}`)
    }
    if (model?.durationLabel) meta.push(`⏱ ${model.durationLabel}`)
    if (!label && tags.length === 0 && meta.length === 0) return
    const box = document.createElement("div")
    box.className = "adm-enrich-hdr px-1.5 pt-1 pb-1.5 mb-1.5 border-b border-slate-800"
    if (label) {
      const titleEl = document.createElement("div")
      titleEl.className = "adm-enrich-title text-slate-200 text-[11px] font-semibold wrap-break-word"
      titleEl.textContent = label
      box.appendChild(titleEl)
    }
    if (meta.length > 0) {
      const metaRow = document.createElement("div")
      metaRow.className = "adm-media-meta text-[11px] text-slate-300 mt-1 flex flex-wrap gap-1"
      for (const text of meta) {
        const chipEl = document.createElement("span")
        chipEl.className = "adm-media-meta-item bg-slate-800 text-slate-200 rounded px-1.5 py-0.5"
        chipEl.textContent = text
        metaRow.appendChild(chipEl)
      }
      box.appendChild(metaRow)
    }
    if (tags.length > 0) {
      const row = document.createElement("div")
      row.className = "adm-tags flex flex-wrap gap-1 mt-1"
      for (const tag of tags) {
        const pill = document.createElement("span")
        pill.className =
          "adm-tag bg-slate-800 text-sky-400 border border-slate-700 rounded-full px-1.5 py-0.5 text-[10px] max-w-[120px] truncate"
        pill.textContent = tag
        row.appendChild(pill)
      }
      box.appendChild(row)
    }
    containerEl.appendChild(box)
  }

  function appendPopupEnrichedTags(containerEl, entry) {
    if (!containerEl || !Array.isArray(entry?.enrichedTags) || entry.enrichedTags.length === 0) return
    const row = document.createElement("div")
    row.className = "tag-row flex flex-wrap gap-1 mt-1"
    for (const tag of entry.enrichedTags.slice(0, 4)) {
      const sp = document.createElement("span")
      sp.className =
        "tag-pill bg-slate-800 text-sky-400 border border-slate-700 rounded-full px-1.5 py-0.5 text-[10px] max-w-[120px] truncate"
      sp.textContent = tag
      row.appendChild(sp)
    }
    containerEl.appendChild(row)
  }

  function pickMediaDownloadExtras(entry, tabId) {
    const extras = {
      enrichedFilename: entry?.enrichedFilename || null,
      enrichedCategory: entry?.enrichedCategory || null,
      enrichedSubdirectory: entry?.enrichedSubdirectory || null,
      enrichedMetadata: entry?.enrichedMetadata || null,
    }
    if (tabId !== undefined) extras.tabId = tabId ?? -1
    return extras
  }

  function mergeEnrichedMediaEntry(prev, entry) {
    const isDrm = Boolean(
      prev?.isDrmHint || prev?.drmProtected || entry.isDrmHint || entry.drmProtected || entry.drm_protected,
    )
    const isLive = typeof entry.isLive === "boolean" ? entry.isLive : Boolean(prev?.isLive)
    if (!prev) return { ...entry, isDrmHint: isDrm, drmProtected: isDrm, isLive }
    return {
      ...prev,
      ...entry,
      pageTitle: entry.pageTitle || prev.pageTitle,
      pageUrl: entry.pageUrl || prev.pageUrl,
      label: entry.label || prev.label,
      isDrmHint: isDrm,
      drmProtected: isDrm,
      isLive,
      durationSeconds: entry.durationSeconds ?? prev.durationSeconds ?? null,
      sizeBytes: entry.sizeBytes != null ? entry.sizeBytes : prev.sizeBytes,
      enrichedFilename: entry.enrichedFilename || prev.enrichedFilename || null,
      enrichedTitle: entry.enrichedTitle || prev.enrichedTitle || null,
      enrichedTags: entry.enrichedTags?.length ? entry.enrichedTags : prev.enrichedTags || [],
      enrichedMetadata: { ...prev.enrichedMetadata, ...entry.enrichedMetadata },
    }
  }

  function applyEnrichmentToPanel(panel, payload) {
    if (!panel || !payload) return false
    if (Array.isArray(payload.entries) && payload.entries.length > 0) {
      const excluded = new Set(
        (Array.isArray(payload.enrichment?.excludeMediaUrls) ? payload.enrichment.excludeMediaUrls : [])
          .map((u) => String(u || "").trim())
          .filter(Boolean),
      )
      const nextMap = new Map()
      for (const item of payload.entries) {
        if (!item?.mediaUrl) continue
        const prev = panel.mediaItems.get(item.mediaUrl)
        const isDrm = Boolean(
          prev?.isDrmHint || prev?.drmProtected || item.isDrmHint || item.drmProtected || item.drm_protected,
        )
        const boundBlobUrl =
          prev?.boundBlobUrl || item.boundBlobUrl || panel.blobTracker?.getBlobForMediaUrl?.(item.mediaUrl) || null
        nextMap.set(item.mediaUrl, {
          ...prev,
          ...item,
          boundBlobUrl,
          isDrmHint: isDrm,
          drmProtected: isDrm,
          durationSeconds: item.durationSeconds ?? prev?.durationSeconds ?? null,
        })
      }
      // Preserve freshly sniffed local streams that arrived while enrichment was in flight
      for (const [url, prev] of panel.mediaItems.entries()) {
        if (!nextMap.has(url) && !excluded.has(url)) {
          nextMap.set(url, prev)
        }
      }
      if (nextMap.size > 0) {
        panel.mediaItems = nextMap
        globalThis.AdmStreamPairing?.pairTabMediaEntries(panel.mediaItems.values())
      }
    }
    if (Array.isArray(payload.extraSubtitles) && payload.extraSubtitles.length > 0 && globalThis.AdmSubtitles) {
      panel.subtitleState.tracks = globalThis.AdmSubtitles.mergeAndDeduplicateSubtitles(
        panel.subtitleState.tracks,
        payload.extraSubtitles,
        {},
      )
    }
    return true
  }

  function createCaptureEnrichCoordinator(extractPageTitleFn) {
    let matchedCaptureRules = []
    let enrichTimer = null
    let lastEnrichSig = ""
    let hasCaptureTarget = false
    let responseSeq = 0
    let noopHost = ""
    const captureBuf = root.AdmCapture?.createPageCaptureBuffer?.() || null

    function schedule(force = false) {
      if (!hasCaptureTarget || !root.AdmCapture) return
      if (matchedCaptureRules.length === 0 && noopHost && noopHost === location.hostname) return
      if (force) lastEnrichSig = ""
      if (enrichTimer) clearTimeout(enrichTimer)
      enrichTimer = setTimeout(() => {
        enrichTimer = null
        if (matchedCaptureRules.length === 0 && noopHost && noopHost === location.hostname) return
        const pageTitle = typeof extractPageTitleFn === "function" ? extractPageTitleFn() : document.title || ""
        const snap =
          matchedCaptureRules.length > 0
            ? root.AdmCapture.collectFieldsForRules(matchedCaptureRules, {
                document,
                pageUrl: location.href,
                pageTitle,
                globals: captureBuf?.globals,
                responses: captureBuf?.responses,
              })
            : { fields: {}, rawSnapshots: {} }
        const activeMediaUrls = window.__adm_floating_bar__?.getActiveBoundUrls?.() || []
        const sig = `${location.href}|${activeMediaUrls.join(",")}|${JSON.stringify(snap.fields)}|${responseSeq}`
        if (!force && sig === lastEnrichSig) return
        lastEnrichSig = sig
        chrome.runtime
          .sendMessage({
            kind: "enrich_capture_for_tab",
            pageUrl: location.href,
            host: location.hostname,
            pageTitle,
            fields: snap.fields,
            rawSnapshots: snap.rawSnapshots,
            activeMediaUrls,
          })
          .then((resp) => {
            if (resp?.noop && matchedCaptureRules.length === 0) {
              noopHost = location.hostname
              return
            }
            if (resp?.ok && !resp.noop) window.__adm_floating_bar__?.applyEnrichment?.(resp)
          })
          .catch(() => {})
      }, 220)
    }

    return {
      getRules: () => matchedCaptureRules,
      getInspectRules: (fallbackRules) => (matchedCaptureRules.length > 0 ? matchedCaptureRules : fallbackRules || []),
      syncRules(captureRules, allLegacyRules, fallbackRules) {
        noopHost = ""
        const previous = matchedCaptureRules
        matchedCaptureRules = root.AdmCapture
          ? root.AdmCapture.matchCaptureRulesForHost(location.hostname, captureRules || [], allLegacyRules || [])
          : fallbackRules || []
        if (previous.some((old) => !matchedCaptureRules.some((next) => old.plugin_id === next.plugin_id))) {
          captureBuf?.reset()
        }
        if (hasCaptureTarget) schedule(true)
      },
      markTargetAndSchedule() {
        hasCaptureTarget = true
        schedule(false)
      },
      onGlobalsSnapshot(globals) {
        captureBuf?.mergeGlobals(globals)
        schedule(false)
      },
      onRuleResponse(url, text) {
        captureBuf?.recordResponse(url, text)
        responseSeq++
        schedule(false)
      },
      schedule,
    }
  }

  function syncBlobBindingToPanel(panel, blobUrl, mediaUrl, mime) {
    if (!panel || !blobUrl || !mediaUrl || !root.AdmActiveBinding) return false
    if (!panel.blobTracker) panel.blobTracker = root.AdmActiveBinding.createBlobBindingTracker()
    const added = panel.blobTracker.bind(blobUrl, mediaUrl)
    let touched = added
    for (const entry of panel.mediaItems.values()) {
      if (root.AdmActiveBinding.urlsReferToSameStream(entry.mediaUrl, mediaUrl)) {
        if (entry.boundBlobUrl !== blobUrl) {
          entry.boundBlobUrl = blobUrl
          touched = true
        }
        if (!entry.mime && mime) entry.mime = mime
      }
    }
    if (touched) globalThis.AdmStreamPairing?.pairTabMediaEntries(panel.mediaItems.values())
    return touched
  }

  function resolveSelectedEntryForPanel(panel) {
    const selectorItems = globalThis.AdmPanelModel
      ? globalThis.AdmPanelModel.buildStreamSelectorItems(panel.mediaItems.values(), panel.probeCache)
      : Array.from(panel.mediaItems.values()).map((entry) => ({
          mediaUrl: entry.mediaUrl,
          mediaKind: entry.mediaKind,
          shortLabel: String(entry.mediaKind || "MEDIA").toUpperCase(),
          isLive: !!entry.isLive,
          entry,
        }))
    if (selectorItems.length === 0) return { selectorItems: [], selected: null }
    const binding = root.AdmActiveBinding?.resolveActiveBoundUrls(
      panel.activeMediaEl,
      panel.blobTracker,
      panel.mediaItems.values(),
    ) || { matchedUrls: [] }
    const current = root.AdmActiveBinding
      ? root.AdmActiveBinding.selectActiveStream(selectorItems, {
          activeBoundUrls: binding.matchedUrls,
          userPickedUrl: panel.userSelectedMediaUrl || null,
          preferredUrls: panel.preferredMediaUrls || [],
        })
      : selectorItems.find((s) => s.mediaUrl === panel.selectedMediaUrl) || selectorItems[0]
    if (current) panel.selectedMediaUrl = current.mediaUrl
    return { selectorItems, selected: current?.entry || null }
  }

  const api = {
    ENRICHMENT_PANEL_STYLES,
    decorateMenuModel,
    appendEnrichedHeaderToMenu,
    appendPopupEnrichedTags,
    pickMediaDownloadExtras,
    mergeEnrichedMediaEntry,
    applyEnrichmentToPanel,
    createCaptureEnrichCoordinator,
    syncBlobBindingToPanel,
    resolveSelectedEntryForPanel,
  }

  root.AdmEnrichmentView = api
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
