// Plugin capture-enrichment UI helpers and content-script coordinator shared by Shadow DOM panel,
// popup UI, panel_model, content/index, and Node tests.
;(function (root) {
  const ENRICHMENT_PANEL_STYLES = `
    .adm-enrich-hdr { padding: 4px 6px 6px; margin-bottom: 5px; border-bottom: 1px solid #1e293b; }
    .adm-enrich-title { color: #e2e8f0; font-size: 11px; font-weight: 600; word-break: break-word; }
    .adm-tags { display: flex; flex-wrap: wrap; gap: 4px; margin-top: 4px; }
    .adm-tag { background: #1e293b; color: #38bdf8; border: 1px solid #334155; border-radius: 999px; padding: 1px 6px; font-size: 10px; max-width: 120px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  `

  function decorateMenuModel(model, entry) {
    if (!model || typeof model !== "object") return model
    const enrichedName = entry?.enrichedFilename || entry?.filename || null
    if (enrichedName && !model.isStandalone && !model.isPairedSplit) {
      model.suggestedTitle = enrichedName
    }
    model.enrichedTags = Array.isArray(entry?.enrichedTags) ? entry.enrichedTags : []
    return model
  }

  function appendEnrichedHeaderToMenu(containerEl, entry) {
    if (!containerEl || !entry) return
    const label = entry.enrichedFilename || entry.enrichedTitle || ""
    const tags = Array.isArray(entry.enrichedTags) ? entry.enrichedTags.filter(Boolean).slice(0, 4) : []
    if (!label && tags.length === 0) return
    const box = document.createElement("div")
    box.className = "adm-enrich-hdr"
    if (label) {
      const titleEl = document.createElement("div")
      titleEl.className = "adm-enrich-title"
      titleEl.textContent = label
      box.appendChild(titleEl)
    }
    if (tags.length > 0) {
      const row = document.createElement("div")
      row.className = "adm-tags"
      for (const tag of tags) {
        const pill = document.createElement("span")
        pill.className = "adm-tag"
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
    row.className = "tag-row"
    for (const tag of entry.enrichedTags.slice(0, 4)) {
      const sp = document.createElement("span")
      sp.className = "tag-pill"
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
    if (!prev) return { ...entry, isDrmHint: isDrm, drmProtected: isDrm }
    return {
      ...prev,
      ...entry,
      pageTitle: entry.pageTitle || prev.pageTitle,
      pageUrl: entry.pageUrl || prev.pageUrl,
      label: entry.label || prev.label,
      isDrmHint: isDrm,
      drmProtected: isDrm,
      isLive: Boolean(prev.isLive || entry.isLive),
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
        matchedCaptureRules = root.AdmCapture
          ? root.AdmCapture.matchCaptureRulesForHost(location.hostname, captureRules || [], allLegacyRules || [])
          : fallbackRules || []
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
      ? globalThis.AdmPanelModel.buildStreamSelectorItems(panel.mediaItems.values())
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
