const msg = (key, fallback) => chrome.i18n?.getMessage(key) || fallback

document.getElementById("title").textContent = msg("popup_title", "ADM")
document.getElementById("capture-label").textContent = msg("label_global_capture", "Global Interception")
document.getElementById("reconnect").textContent = msg("btn_reconnect", "Reconnect")
document.getElementById("sync-grabber-cookie").textContent = msg(
  "btn_sync_grabber_cookie",
  "Sync Site Cookie to Grabber",
)
document.getElementById("sec-media").textContent = msg("sec_media", "Detected Media")
document.getElementById("sec-tasks").textContent = msg("sec_tasks", "Active Tasks")

let currentCaptureEnabled = true
let lastMediaSignature = null
let lastSubtitlesSignature = null
let lastTasksSignature = null
let refreshInFlight = false
let lastState = null
let activeTab = null

// Per-mediaUrl UI state preserved across 1s background polling so open <select> menus never reset.
const mediaUiState = new Map()

function getOrCreateMediaUi(mediaUrl) {
  if (!mediaUiState.has(mediaUrl)) {
    mediaUiState.set(mediaUrl, {
      expanded: false,
      status: "idle", // "idle" | "loading" | "ready" | "error"
      error: null,
      probeResult: null,
      videoId: "",
      audioId: "",
      subtitleId: "",
      audioOnly: false,
      liveStarted: false,
    })
  }
  return mediaUiState.get(mediaUrl)
}

const BTN_PRIMARY_CLS =
  "bg-ext-primary hover:bg-ext-primary-hover disabled:bg-slate-600 disabled:text-ext-muted disabled:cursor-not-allowed text-white border-0 rounded px-2.5 py-1 cursor-pointer text-xs"
const BTN_SECONDARY_CLS =
  "secondary bg-ext-border hover:bg-slate-600 disabled:bg-slate-600 disabled:text-ext-muted disabled:cursor-not-allowed text-white border-0 rounded px-2.5 py-1 cursor-pointer text-xs"
const BTN_LIVE_CLS =
  "live-btn bg-red-600 hover:bg-red-700 disabled:bg-slate-600 disabled:text-ext-muted disabled:cursor-not-allowed text-white border-0 rounded px-2.5 py-1 cursor-pointer text-xs"
const PICKER_LABEL_CLS = "flex flex-col gap-0.5 text-[11px] text-slate-300"
const PICKER_SELECT_CLS = "w-full bg-ext-bg text-slate-50 border border-ext-border rounded px-1.5 py-1 text-[11px]"

function renderCaptureToggle(enabled) {
  currentCaptureEnabled = enabled !== false
  const bar = document.getElementById("capture-bar")
  const stateEl = document.getElementById("capture-state")
  const btn = document.getElementById("capture-toggle")
  bar.classList.toggle("paused", !currentCaptureEnabled)
  stateEl.textContent = currentCaptureEnabled
    ? msg("capture_enabled_hint", "Intercepting matching browser downloads")
    : msg("capture_paused_hint", "Paused — browser handles downloads natively")
  btn.textContent = currentCaptureEnabled ? msg("btn_capture_on", "Enabled") : msg("btn_capture_off", "Paused")
  btn.classList.toggle("on", currentCaptureEnabled)
  btn.classList.toggle("off", !currentCaptureEnabled)
  btn.setAttribute("aria-pressed", String(currentCaptureEnabled))
}

async function probeMediaEntry(entry) {
  const ui = getOrCreateMediaUi(entry.mediaUrl)
  ui.expanded = true
  if (ui.status === "loading" || ui.status === "ready") {
    renderMediaList(lastState?.media || [], activeTab)
    return
  }
  if (entry.mediaKind !== "hls" && entry.mediaKind !== "dash") {
    ui.status = "ready"
    ui.probeResult = null
    renderMediaList(lastState?.media || [], activeTab)
    return
  }
  ui.status = "loading"
  ui.error = null
  renderMediaList(lastState?.media || [], activeTab)
  try {
    const resp = await chrome.runtime.sendMessage({
      kind: "probe_media_for_panel",
      mediaUrl: entry.mediaUrl,
      pageUrl: entry.pageUrl || activeTab?.url || null,
      pageTitle: entry.pageTitle || activeTab?.title || null,
    })
    if (resp?.ok && resp.result) {
      ui.status = "ready"
      ui.probeResult = resp.result
      const model = AdmRules.buildPopupMediaPickerModel(resp.result, entry)
      ui.videoId = model.videoVariants[0]?.id || ""
      ui.audioId = model.audioTracks[0]?.id || ""
      ui.subtitleId = ""
      ui.audioOnly = false
    } else {
      ui.status = "error"
      ui.error = resp?.error || msg("err_probe_failed", "Probe failed")
    }
  } catch (err) {
    ui.status = "error"
    ui.error = String(err)
  }
  renderMediaList(lastState?.media || [], activeTab)
}

function submitMediaDownload(entry, selection, suggestedTitle, isLive = false) {
  const ui = getOrCreateMediaUi(entry.mediaUrl)
  const attachments = popupSubRenderer?.getCompanionAttachments(lastPopupSubState?.state?.subtitlePreferences) || null
  const pairedUrl = !selection && entry.pairedAudioUrl ? (ui.pairedAudioUrl ?? entry.pairedAudioUrl) : undefined
  const baseSel =
    selection ||
    (pairedUrl !== undefined
      ? { video_id: null, audio_id: null, subtitle_id: null, audio_only: false, audio_url: pairedUrl }
      : null)
  const enrichedSelection =
    baseSel && attachments && !baseSel.audio_only
      ? { ...baseSel, subtitle_attachments: attachments }
      : baseSel ||
        (attachments
          ? { video_id: null, audio_id: null, subtitle_id: null, audio_only: false, subtitle_attachments: attachments }
          : null)
  chrome.runtime
    .sendMessage({
      kind: "popup_download_media",
      mediaUrl: entry.mediaUrl,
      mediaKind: entry.mediaKind,
      mime: entry.mime || null,
      sizeBytes: entry.sizeBytes ?? null,
      isLive: Boolean(isLive),
      pageUrl: entry.pageUrl || activeTab?.url || null,
      pageTitle: entry.pageTitle || activeTab?.title || null,
      filename: suggestedTitle || entry.enrichedFilename || entry.pageTitle || activeTab?.title || null,
      ...(globalThis.AdmEnrichmentView?.pickMediaDownloadExtras(entry, activeTab?.id) || {
        tabId: activeTab?.id ?? -1,
      }),
      pairedAudioUrl: pairedUrl ?? entry.pairedAudioUrl ?? null,
      selection: enrichedSelection,
      subtitleAttachments: attachments,
    })
    .then((resp) => {
      const fb = globalThis.AdmPanelModel?.formatDownloadFeedback(resp, isLive, msg)
      if (fb) showSyncFeedback(fb.text, fb.isError)
      if (resp?.downsubRecommended && popupSubRenderer) {
        popupSubRenderer.highlightDownSub = true
        popupSubRenderer.lastNotice =
          "字幕链接已失效：源站未提供该字幕文件，直连与自动兜底均失败，请点击 DownSub 兜底获取。"
        if (lastPopupSubState) renderPopupSubtitles(lastPopupSubState.state, lastPopupSubState.tab)
      }
      if (isLive && resp?.ok !== false) {
        ui.liveStarted = true
        renderMediaList(lastState?.media || [], activeTab)
      }
      refresh()
    })
    .catch((err) => showSyncFeedback(String(err), true))
}

function buildPickerPanel(entry, ui) {
  const panel = document.createElement("div")
  panel.className = "picker mt-2 pt-2 border-t border-ext-border flex flex-col gap-1.5"

  if (ui.status === "loading") {
    const note = document.createElement("div")
    note.className = "status-note text-ext-muted text-[11px]"
    note.textContent = msg("status_probing", "Probing variants & tracks...")
    panel.appendChild(note)
    return panel
  }

  if (ui.status === "error") {
    const errDiv = document.createElement("div")
    errDiv.className = "drm-banner bg-red-950 border border-red-800 text-red-200 rounded-[5px] px-2 py-1.5 text-[11px]"
    errDiv.textContent = ui.error || msg("err_probe_failed", "Probe failed")
    panel.appendChild(errDiv)
    return panel
  }

  const model = AdmRules.buildPopupMediaPickerModel(ui.probeResult, entry)
  if (model.drmProtected) {
    const drmDiv = document.createElement("div")
    drmDiv.className = "drm-banner bg-red-950 border border-red-800 text-red-200 rounded-[5px] px-2 py-1.5 text-[11px]"
    drmDiv.textContent = `🔒 ${model.drmMessage || msg("badge_drm_disabled", "DRM Protected — Download Disabled")}`
    panel.appendChild(drmDiv)
    return panel
  }

  let videoSel = null
  if (model.videoVariants.length > 0) {
    const lbl = document.createElement("label")
    lbl.className = PICKER_LABEL_CLS
    lbl.textContent = msg("label_video_variant", "Video Quality")
    videoSel = document.createElement("select")
    videoSel.className = PICKER_SELECT_CLS
    for (const v of model.videoVariants) {
      const opt = document.createElement("option")
      opt.value = v.id
      opt.textContent = v.label
      videoSel.appendChild(opt)
    }
    if (ui.videoId) videoSel.value = ui.videoId
    videoSel.disabled = ui.audioOnly
    videoSel.onchange = () => {
      ui.videoId = videoSel.value
    }
    lbl.appendChild(videoSel)
    panel.appendChild(lbl)
  }

  if (model.audioTracks.length > 0) {
    const lbl = document.createElement("label")
    lbl.className = PICKER_LABEL_CLS
    lbl.textContent = msg("label_audio_track", "Audio Track")
    const audioSel = document.createElement("select")
    audioSel.className = PICKER_SELECT_CLS
    for (const a of model.audioTracks) {
      const opt = document.createElement("option")
      opt.value = a.id
      opt.textContent = a.label
      audioSel.appendChild(opt)
    }
    if (ui.audioId) audioSel.value = ui.audioId
    audioSel.onchange = () => {
      ui.audioId = audioSel.value
    }
    lbl.appendChild(audioSel)
    panel.appendChild(lbl)
  }

  let subSel = null
  if (model.subtitleTracks.length > 0) {
    const lbl = document.createElement("label")
    lbl.className = PICKER_LABEL_CLS
    lbl.textContent = msg("label_subtitle_track", "Subtitle Track")
    subSel = document.createElement("select")
    subSel.className = PICKER_SELECT_CLS
    const noneOpt = document.createElement("option")
    noneOpt.value = ""
    noneOpt.textContent = msg("opt_subtitle_none", "None")
    subSel.appendChild(noneOpt)
    for (const st of model.subtitleTracks) {
      const opt = document.createElement("option")
      opt.value = st.id
      opt.textContent = st.label
      subSel.appendChild(opt)
    }
    subSel.value = ui.subtitleId || ""
    subSel.disabled = ui.audioOnly
    subSel.onchange = () => {
      ui.subtitleId = subSel.value
    }
    lbl.appendChild(subSel)
    panel.appendChild(lbl)
  }

  if (model.audioTracks.length > 0 || model.videoVariants.length > 0) {
    const checkLbl = document.createElement("label")
    checkLbl.className = "check-row flex flex-row items-center gap-1.5 text-[11px] text-slate-300 cursor-pointer"
    const cb = document.createElement("input")
    cb.type = "checkbox"
    cb.checked = ui.audioOnly
    cb.onchange = () => {
      ui.audioOnly = cb.checked
      if (videoSel) videoSel.disabled = ui.audioOnly
      if (subSel) subSel.disabled = ui.audioOnly
    }
    const span = document.createElement("span")
    span.textContent = msg("label_audio_only", "Audio Only")
    checkLbl.appendChild(cb)
    checkLbl.appendChild(span)
    panel.appendChild(checkLbl)
  }

  const dlBtn = document.createElement("button")
  dlBtn.type = "button"
  if (model.isLive) {
    dlBtn.className = BTN_LIVE_CLS
    dlBtn.textContent = `🔴 ${msg("btn_record_live", "Record Live")}`
  } else {
    dlBtn.className = BTN_PRIMARY_CLS
    dlBtn.textContent = msg("btn_download_selected", "Download Selected")
  }
  dlBtn.onclick = () => {
    const selection = AdmRules.buildPopupMediaSelection(model, ui)
    submitMediaDownload(entry, selection, model.suggestedTitle, !!model.isLive)
  }
  panel.appendChild(dlBtn)
  return panel
}

function renderMediaList(mediaItems, tab) {
  const mediaEl = document.getElementById("media")
  mediaEl.textContent = ""
  if (!mediaItems.length) {
    const emptyEl = document.createElement("div")
    emptyEl.className = "empty text-slate-500 text-xs"
    emptyEl.textContent = msg("empty_media", "No media detected.")
    mediaEl.appendChild(emptyEl)
    return
  }

  for (const m of mediaItems) {
    const ui = getOrCreateMediaUi(m.mediaUrl)
    const isManifest = globalThis.AdmMediaFilter
      ? AdmMediaFilter.isManifestKind(m.mediaKind)
      : m.mediaKind === "hls" || m.mediaKind === "dash"
    const isSubtitle = globalThis.AdmMediaFilter
      ? AdmMediaFilter.isSubtitleMediaEntry
        ? AdmMediaFilter.isSubtitleMediaEntry(m)
        : AdmMediaFilter.isSubtitleKind(m.mediaKind)
      : m.mediaKind === "vtt" || m.mediaKind === "srt"
    const isLive =
      ui.probeResult && typeof ui.probeResult.is_live === "boolean"
        ? ui.probeResult.is_live
        : Boolean(m.isLive)
    const sizeLabel = globalThis.AdmPanelModel?.formatBytesShort(m.sizeBytes) || ""
    const div = document.createElement("div")
    div.className = "item bg-ext-surface rounded-md p-2 mb-2 text-xs"
    const titleText = m.enrichedFilename || m.enrichedTitle || m.pageTitle || tab?.title || ""
    const metaSuffix = [m.label, sizeLabel].filter(Boolean).join(" · ")

    const headEl = document.createElement("div")
    headEl.className = "media-head"
    if (isLive) {
      const liveBadge = document.createElement("span")
      liveBadge.className =
        "live-badge inline-block bg-red-600 text-white text-[10px] font-bold px-1.5 py-px rounded-full mr-1"
      liveBadge.textContent = "LIVE"
      headEl.appendChild(liveBadge)
    }
    const kindEl = document.createElement("strong")
    kindEl.textContent = isSubtitle
      ? `[${String(m.mediaKind || "MEDIA").toUpperCase()} · ${msg("panel_subtitle_badge", "字幕")}]`
      : `[${String(m.mediaKind || "MEDIA").toUpperCase()}]`
    headEl.appendChild(kindEl)
    headEl.appendChild(document.createTextNode(" "))
    const titleEl = document.createElement("span")
    titleEl.className = "title"
    titleEl.textContent = metaSuffix ? `${titleText} (${metaSuffix})` : titleText
    headEl.appendChild(titleEl)
    div.appendChild(headEl)
    globalThis.AdmEnrichmentView?.appendPopupEnrichedTags(div, m)

    const urlEl = document.createElement("div")
    urlEl.className = "url break-all text-ext-muted text-[11px] my-1 mb-1.5"
    urlEl.textContent = m.mediaUrl
    div.appendChild(urlEl)

    if (isManifest) {
      headEl.classList.add("cursor-pointer")
      headEl.onclick = () => {
        if (ui.expanded) {
          ui.expanded = false
          renderMediaList(mediaItems, tab)
        } else {
          probeMediaEntry(m)
        }
      }
    }

    const actions = document.createElement("div")
    actions.className = "actions flex gap-1.5 flex-wrap"

    if (isManifest) {
      const probeBtn = document.createElement("button")
      probeBtn.type = "button"
      probeBtn.className = BTN_SECONDARY_CLS
      probeBtn.textContent = ui.expanded
        ? msg("btn_hide_quality", "Hide Options")
        : msg("btn_select_quality", "Select Quality")
      probeBtn.onclick = () => {
        if (ui.expanded) {
          ui.expanded = false
          renderMediaList(mediaItems, tab)
        } else {
          probeMediaEntry(m)
        }
      }
      actions.appendChild(probeBtn)
    }

    const quickBtn = document.createElement("button")
    quickBtn.type = "button"
    if (isLive) {
      quickBtn.className = BTN_LIVE_CLS
      quickBtn.textContent = `🔴 ${msg("btn_record_live", "Record Live")}`
    } else if (isSubtitle) {
      quickBtn.className = BTN_PRIMARY_CLS
      quickBtn.textContent = msg("btn_download_subtitle", "Download Subtitle")
    } else if (isManifest || m.pairedAudioUrl) {
      quickBtn.className = BTN_PRIMARY_CLS
      quickBtn.textContent = msg("btn_download_remux", "Download & Remux")
    } else {
      quickBtn.className = BTN_PRIMARY_CLS
      quickBtn.textContent = msg("btn_download_file", "Download File")
    }
    quickBtn.disabled = !!m.isDrmHint || !!ui.probeResult?.is_drm_protected
    quickBtn.onclick = () => {
      const targetName =
        !isManifest && globalThis.AdmMediaFilter ? AdmMediaFilter.buildMediaFilename(m, titleText) : titleText
      submitMediaDownload(m, null, targetName, isLive)
    }
    actions.appendChild(quickBtn)
    div.appendChild(actions)
    if (!isManifest && m.pairedAudioUrl) globalThis.AdmPanelModel?.appendPopupPairedAudioRow(div, m, ui, msg)

    if (ui.liveStarted) {
      const note = document.createElement("div")
      note.className =
        "live-note bg-green-950 border border-green-500 text-green-100 rounded-[5px] px-2 py-[5px] text-[11px] mt-1.5"
      note.textContent = `🔴 ${msg("status_live_started", "Live recording started in ADM")}`
      div.appendChild(note)
    }

    if (ui.expanded && isManifest) {
      div.appendChild(buildPickerPanel(m, ui))
    }
    mediaEl.appendChild(div)
  }
}

function renderTasks(tasks) {
  const tasksEl = document.getElementById("tasks")
  tasksEl.textContent = ""
  if (!tasks.length) {
    const emptyEl = document.createElement("div")
    emptyEl.className = "empty text-slate-500 text-xs"
    emptyEl.textContent = msg("empty_tasks", "No downloads yet.")
    tasksEl.appendChild(emptyEl)
    return
  }
  for (const t of tasks) {
    const pct = t.total_bytes
      ? `${((t.downloaded_bytes * 100) / t.total_bytes).toFixed(1)}%`
      : `${t.downloaded_bytes} B`
    const div = document.createElement("div")
    div.className = "item bg-ext-surface rounded-md p-2 mb-2 text-xs"
    div.textContent = `${t.filename} — ${t.status} (${pct}, ${Math.round(t.speed_bps / 1024)} KB/s)`
    tasksEl.appendChild(div)
  }
}

async function refresh() {
  if (refreshInFlight) return
  refreshInFlight = true
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
    activeTab = tab || null
    const state = await chrome.runtime.sendMessage({ kind: "popup_state", tabId: tab?.id ?? -1 })
    if (!state) return
    lastState = state

    const badge = document.getElementById("status")
    badge.textContent = msg(`status_${state.mode}`, state.mode)
    badge.classList.remove("ws", "native", "paused", "disconnected")
    if (state.mode) badge.classList.add(state.mode)

    renderCaptureToggle(state.captureEnabled)
    renderEndpointPanel(state)

    const mediaList = state.media || []
    const sig = mediaList
      .map(
        (m) =>
          `${m.mediaUrl}|${m.enrichedFilename || m.pageTitle || ""}|${(m.enrichedTags || []).join(",")}|${m.isDrmHint ? 1 : 0}|${m.isLive ? 1 : 0}|${m.sizeBytes ?? ""}|${m.pairedAudioUrl || ""}|${(m.candidateAudioTracks || []).length}`,
      )
      .join("\n")
    if (sig !== lastMediaSignature) {
      lastMediaSignature = sig
      const activeUrls = new Set(mediaList.map((m) => m.mediaUrl))
      for (const key of mediaUiState.keys()) {
        if (!activeUrls.has(key)) mediaUiState.delete(key)
      }
      renderMediaList(mediaList, tab)
    }

    const subSig = `${(state.subtitles?.tracks || []).map((t) => `${t.id}:${t.url}`).join("\n")}|${(state.subtitles?.translationLanguages || []).length}|${mediaList.length > 0 ? 1 : 0}|${tab?.url || ""}`
    if (subSig !== lastSubtitlesSignature) {
      lastSubtitlesSignature = subSig
      renderPopupSubtitles(state, tab)
    } else {
      lastPopupSubState = { state, tab }
    }

    const tasks = state.tasks || []
    const tasksSig = tasks
      .map((t) => `${t.task_id}|${t.filename}|${t.status}|${t.downloaded_bytes}|${t.total_bytes}|${t.speed_bps}`)
      .join("\n")
    if (tasksSig !== lastTasksSignature) {
      lastTasksSignature = tasksSig
      renderTasks(tasks)
    }
  } finally {
    refreshInFlight = false
  }
}

let popupSubRenderer = null
let lastPopupSubState = null
let endpointPanel = null
function renderEndpointPanel(state) {
  const el = document.getElementById("endpoint-panel")
  if (!el || !globalThis.AdmEndpointPanel) return
  if (!endpointPanel) {
    endpointPanel = new globalThis.AdmEndpointPanel({
      container: el,
      msg,
      onChanged: () => setTimeout(refresh, 350),
      onFeedback: (text, isError) => showSyncFeedback(text, isError),
    })
  }
  endpointPanel.update(state.endpoints, state.connectionError)
}
function renderPopupSubtitles(state, tab) {
  const el = document.getElementById("subtitles")
  if (!el || !globalThis.AdmSubtitlePanelRenderer) return
  lastPopupSubState = { state, tab }
  if (!popupSubRenderer) {
    popupSubRenderer = new globalThis.AdmSubtitlePanelRenderer({
      onStateChange: () => lastPopupSubState && renderPopupSubtitles(lastPopupSubState.state, lastPopupSubState.tab),
    })
  }
  popupSubRenderer.applyPreferences(state.subtitlePreferences)
  el.replaceChildren()
  popupSubRenderer.renderInto(el, {
    subtitleState: state.subtitles || { tracks: [], translationLanguages: [] },
    subtitlePreferences: state.subtitlePreferences || null,
    hasVideo: (state.media || []).length > 0,
    pageUrl: state.subtitles?.pageUrl || tab?.url || "",
    pageTitle: state.subtitles?.pageTitle || tab?.title || "",
  })
}

document.getElementById("capture-toggle").onclick = async () => {
  const next = !currentCaptureEnabled
  const resp = await chrome.runtime.sendMessage({ kind: "popup_set_capture_enabled", enabled: next })
  renderCaptureToggle(resp?.captureEnabled ?? next)
}

document.getElementById("reconnect").onclick = async () => {
  await chrome.runtime.sendMessage({ kind: "popup_reconnect" })
  setTimeout(refresh, 400)
}

let syncFeedbackTimer = null
function showSyncFeedback(text, isError = false) {
  const el = document.getElementById("sync-feedback")
  if (!el) return
  el.textContent = text
  el.classList.toggle("error", !!isError)
  el.hidden = false
  if (syncFeedbackTimer) clearTimeout(syncFeedbackTimer)
  syncFeedbackTimer = setTimeout(() => {
    el.hidden = true
  }, 5000)
}

document.getElementById("sync-grabber-cookie").onclick = async () => {
  const btn = document.getElementById("sync-grabber-cookie")
  const prevText = btn.textContent
  btn.disabled = true
  btn.textContent = msg("status_syncing_cookie", "Syncing cookie...")
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
    const target = tab || activeTab
    const resp = await chrome.runtime.sendMessage({
      kind: "popup_sync_grabber_cookie",
      tabId: target?.id ?? null,
      url: target?.url || null,
      cookieStoreId: target?.cookieStoreId || null,
    })
    if (resp?.ok) {
      const text = msg("status_cookie_synced", "Synced cookie for {host} to Site Grabber").replace(
        "{host}",
        resp.host || "",
      )
      showSyncFeedback(text, false)
    } else if (resp?.errorCode === "disconnected") {
      showSyncFeedback(msg("err_cookie_sync_disconnected", "ADM daemon is not connected"), true)
    } else if (resp?.errorCode === "unsupported") {
      showSyncFeedback(msg("err_cookie_sync_unsupported", "Current page does not support site cookies"), true)
    } else if (resp?.errorCode === "empty") {
      const text = msg("err_cookie_sync_empty", "No cookies found for {host}").replace("{host}", resp.host || "")
      showSyncFeedback(text, true)
    } else {
      showSyncFeedback(resp?.error || msg("err_cookie_sync_failed", "Failed to sync site cookie"), true)
    }
  } catch (err) {
    showSyncFeedback(String(err), true)
  } finally {
    btn.disabled = false
    btn.textContent = prevText
  }
}

refresh()
setInterval(refresh, 1000)
