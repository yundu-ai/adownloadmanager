// Isolated Shadow DOM floating media download bar anchored to visible <video> or <audio> players (ADR-0002).
;(() => {
  if (window.__adm_shadow_panel_init__) return
  window.__adm_shadow_panel_init__ = true

  const MAX_MEDIA_ITEMS = 80
  const MAX_PROBE_CACHE = 32
  const PANEL_POS_STORAGE_KEY = "__adm_panel_pos_v1__"
  const DRAG_THRESHOLD_PX = 5
  let isTopFrame = true
  try {
    isTopFrame = typeof window.top === "undefined" || window.top === window
  } catch {
    isTopFrame = false
  }

  function loadSavedPosition() {
    try {
      const raw = window.localStorage?.getItem(PANEL_POS_STORAGE_KEY)
      if (!raw) return null
      const parsed = JSON.parse(raw)
      if (parsed && typeof parsed.left === "number" && typeof parsed.top === "number") {
        if (Number.isFinite(parsed.left) && Number.isFinite(parsed.top)) {
          return { left: parsed.left, top: parsed.top }
        }
      }
    } catch {}
    return null
  }

  function saveCustomPosition(pos) {
    try {
      if (!pos) window.localStorage?.removeItem(PANEL_POS_STORAGE_KEY)
      else window.localStorage?.setItem(PANEL_POS_STORAGE_KEY, JSON.stringify({ left: pos.left, top: pos.top }))
    } catch {}
  }

  function t(key, fallback) {
    try {
      return chrome?.i18n?.getMessage?.(key) || fallback
    } catch {
      return fallback
    }
  }

  class AdmMediaFloatingBar {
    constructor() {
      this.mediaItems = new Map() // mediaUrl -> entry (bounded)
      this.probeCache = new Map() // mediaUrl -> MediaProbeResultDto (bounded)
      this.subtitleState = { tracks: [], translationLanguages: [], timedtextContext: null }
      this.subtitlePreferences = null
      this.subRenderer = null
      this.mediaPanelSettings = globalThis.AdmMediaFilter
        ? globalThis.AdmMediaFilter.normalizeMediaPanelSettings(null)
        : { excluded_domains: [], capture_audio_players: true }
      this.hostEl = null
      this.shadow = null
      this.wrapEl = null
      this.barEl = null
      this.dragHandleEl = null
      this.barBtn = null
      this.hideBtn = null
      this.menuEl = null
      this.toastEl = null
      this.activeMediaEl = null
      this.activeVideoKey = ""
      this.selectedMediaUrl = null
      this.userSelectedMediaUrl = null
      this.preferredMediaUrls = []
      this.menuOpen = false
      this.hiddenForSession = false
      this.autoBestQuality = false
      this.toastTimer = null
      this.customPos = loadSavedPosition()
      this.isDragging = false
      this.suppressNextClick = false
      this.trackingActive = false
      this.mo = null
      this.moTimer = null
      this.rafId = null
      this.rafScheduled = false
      this.pairDirty = false
      this.menuRenderScheduled = false
      this.liveVideos = document.getElementsByTagName("video")
      this.liveAudios = document.getElementsByTagName("audio")
      this.lastUi = { visible: false, left: "", top: "", right: "", text: "", allDrm: false, anyLive: false }
      this._onViewportEvent = () => this.scheduleRefreshPosition()
      this._onDocClick = () => {
        if (this.menuOpen) this.closeMenu()
      }
      this._onDomReady = () => {
        if (this.trackingActive) this.attachObserver()
      }
    }

    ensureSubRenderer() {
      if (!this.subRenderer && globalThis.AdmSubtitlePanelRenderer) {
        this.subRenderer = new globalThis.AdmSubtitlePanelRenderer({
          onStateChange: () => {
            if (this.menuOpen) this.scheduleMenuRender()
          },
          onAfterAction: () => this.closeMenu(),
        })
        if (this.subtitlePreferences) this.subRenderer.applyPreferences(this.subtitlePreferences)
      }
      return this.subRenderer
    }

    ensureMounted() {
      if (this.hostEl) {
        if (!this.hostEl.isConnected && document.documentElement) {
          document.documentElement.appendChild(this.hostEl)
        }
        return true
      }
      if (!document.documentElement) return false
      const host = document.createElement("adm-download-panel")
      host.style.cssText =
        "position:fixed;z-index:2147483647;display:none;pointer-events:auto;font-family:system-ui,sans-serif;"
      const shadow = host.attachShadow({ mode: "open" })
      const css = globalThis.AdmExtensionTailwindCss || ""
      shadow.innerHTML = `
        <style>${css}
          :host { font-size: 14px; line-height: 1.45; }
          .adm-wrap { position: relative; display: inline-block; font-size: 14px; }
          .adm-bar { display: inline-flex; align-items: stretch; border-radius: 8px; }
          .adm-drag-handle { padding: 0 7px !important; font-size: 13px !important; }
          .adm-btn { padding: 6px 12px !important; font-size: 13px !important; line-height: 1.3 !important; gap: 6px !important; }
          .adm-hide-btn { padding: 0 9px !important; font-size: 15px !important; }
          .adm-toast {
            position: absolute; top: calc(100% + 6px); right: 0; white-space: nowrap;
            padding: 6px 10px !important; font-size: 12px !important; z-index: 2;
          }
          .adm-wrap.align-left .adm-toast { right: auto; left: 0; }
          .adm-wrap.open-up .adm-toast { top: auto; bottom: calc(100% + 6px); }
          .adm-menu {
            position: absolute; top: calc(100% + 6px); right: 0;
            width: 380px; min-width: 320px; max-width: min(440px, calc(100vw - 16px));
            max-height: 420px; padding: 10px !important; font-size: 13px !important;
            line-height: 1.45 !important; box-sizing: border-box; z-index: 1;
          }
          .adm-wrap.align-left .adm-menu { right: auto; left: 0; }
          .adm-wrap.open-up .adm-menu { top: auto; bottom: calc(100% + 6px); }
          .adm-menu button, .adm-menu select, .adm-menu input { font-size: 13px !important; }
          .adm-menu .adm-item { padding: 8px 10px !important; font-size: 13px !important; line-height: 1.45 !important; }
        </style>
        <div class="adm-wrap group">
          <div class="adm-bar group/bar inline-flex items-stretch rounded-md overflow-hidden shadow-lg border border-white/20 select-none touch-none [&.dragging]:cursor-grabbing [&.dragging]:opacity-90 [&.dragging]:shadow-2xl">
            <button class="adm-drag-handle bg-slate-900/90 text-slate-400 border-0 border-r border-white/15 cursor-grab inline-flex items-center leading-none touch-none select-none hover:bg-slate-900 hover:text-slate-50 group-[.dragging]/bar:cursor-grabbing" type="button" title="" aria-label="Drag">⋮⋮</button>
            <button class="adm-btn bg-linear-to-br bg-black from-blue-600 to-blue-700 hover:from-blue-700 hover:to-blue-800 text-white border-0 font-semibold cursor-pointer inline-flex items-center whitespace-nowrap [&.live]:from-red-600 [&.live]:to-red-700 [&.live]:hover:from-red-700 [&.live]:hover:to-red-800 [&.drm]:bg-none [&.drm]:bg-slate-600 [&.drm]:text-slate-300 [&.drm]:cursor-not-allowed group-[.dragging]/bar:cursor-grabbing" type="button">⬇ ADM</button>
            <button class="adm-hide-btn bg-slate-900/85 text-slate-300 border-0 border-l border-white/20 font-bold cursor-pointer leading-none hover:bg-slate-900 hover:text-white" type="button" title="">×</button>
          </div>
          <div class="adm-toast hidden [&.show]:block bg-green-900 text-green-100 border border-green-500 rounded-md font-semibold shadow-md [&.error]:bg-red-900 [&.error]:text-red-200 [&.error]:border-red-500"></div>
          <div class="adm-menu hidden [&.open]:block overflow-y-auto bg-slate-900 text-slate-50 border border-slate-700 rounded-lg shadow-2xl"></div>
        </div>
      `
      this.hostEl = host
      this.shadow = shadow
      this.wrapEl = shadow.querySelector(".adm-wrap")
      this.barEl = shadow.querySelector(".adm-bar")
      this.dragHandleEl = shadow.querySelector(".adm-drag-handle")
      this.barBtn = shadow.querySelector(".adm-btn")
      this.hideBtn = shadow.querySelector(".adm-hide-btn")
      this.toastEl = shadow.querySelector(".adm-toast")
      this.menuEl = shadow.querySelector(".adm-menu")
      this.dragHandleEl.title = t("panel_drag_tooltip", "Drag to move (double-click to reset)")
      this.hideBtn.title = t("panel_hide_once", "Hide once")

      this.bindDragHandlers()
      this.barBtn.addEventListener("click", (e) => {
        e.stopPropagation()
        if (this.suppressNextClick) {
          this.suppressNextClick = false
          return
        }
        this.onButtonClick()
      })
      this.dragHandleEl.addEventListener("click", (e) => e.stopPropagation())
      this.dragHandleEl.addEventListener("dblclick", (e) => {
        e.stopPropagation()
        this.resetCustomPosition()
      })
      this.hideBtn.addEventListener("click", (e) => {
        e.stopPropagation()
        this.hideForSession()
      })
      this.menuEl.addEventListener("click", (e) => e.stopPropagation())
      document.addEventListener("click", this._onDocClick)
      document.documentElement.appendChild(host)
      return true
    }

    bindDragHandlers() {
      if (!this.barEl) return
      let pointerId = null
      let startX = 0
      let startY = 0
      let origLeft = 0
      let origTop = 0
      let moved = false

      const finishDrag = (ev) => {
        if (pointerId === null || (ev && ev.pointerId !== pointerId)) return
        if (typeof this.barEl.releasePointerCapture === "function") {
          try {
            this.barEl.releasePointerCapture(pointerId)
          } catch {}
        }
        pointerId = null
        this.isDragging = false
        this.barEl.classList.remove("dragging")
        if (moved && this.customPos) {
          this.suppressNextClick = true
          saveCustomPosition(this.customPos)
          if (this.menuOpen) this.updateMenuPlacement()
          setTimeout(() => {
            this.suppressNextClick = false
          }, 0)
        }
        moved = false
      }

      this.barEl.addEventListener("pointerdown", (ev) => {
        if (ev.button !== 0 && ev.pointerType === "mouse") return
        if (ev.target === this.hideBtn) return
        const rect = this.barEl.getBoundingClientRect()
        pointerId = ev.pointerId
        startX = ev.clientX
        startY = ev.clientY
        origLeft = rect.left
        origTop = rect.top
        moved = false
      })

      window.addEventListener("pointermove", (ev) => {
        if (pointerId === null || ev.pointerId !== pointerId) return
        const dx = ev.clientX - startX
        const dy = ev.clientY - startY
        if (!moved) {
          if (Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) return
          moved = true
          this.isDragging = true
          this.barEl.classList.add("dragging")
          // Capture only after a real drag starts. Capturing on pointerdown retargets
          // pointerup (and therefore click) to the bar, so the ADM button never receives it.
          if (typeof this.barEl.setPointerCapture === "function") {
            try {
              this.barEl.setPointerCapture(pointerId)
            } catch {}
          }
          if (this.menuOpen) this.closeMenu()
        }
        ev.preventDefault()
        const barRect = this.barEl.getBoundingClientRect()
        const raw = { left: origLeft + dx, top: origTop + dy }
        const clamped = globalThis.AdmPanelModel?.clampPanelPosition
          ? globalThis.AdmPanelModel.clampPanelPosition(
              raw,
              { width: barRect.width || 120, height: barRect.height || 32 },
              { width: window.innerWidth, height: window.innerHeight },
              8,
            )
          : { left: Math.max(8, Math.round(raw.left)), top: Math.max(8, Math.round(raw.top)) }
        this.customPos = clamped
        this.applyFixedCoords(clamped.left, clamped.top, null)
      })

      window.addEventListener("pointerup", finishDrag)
      window.addEventListener("pointercancel", finishDrag)
    }

    resetCustomPosition() {
      this.customPos = null
      saveCustomPosition(null)
      this.lastUi.left = ""
      this.lastUi.right = ""
      this.lastUi.top = ""
      this.scheduleRefreshPosition()
      if (this.menuOpen) this.scheduleMenuRender()
    }

    applyFixedCoords(leftPx, topPx, rightPx) {
      if (!this.hostEl) return
      const nextTop = `${Math.round(topPx)}px`
      const nextLeft = leftPx != null ? `${Math.round(leftPx)}px` : "auto"
      const nextRight = rightPx != null ? `${Math.round(rightPx)}px` : "auto"
      if (this.lastUi.top !== nextTop) {
        this.hostEl.style.top = nextTop
        this.lastUi.top = nextTop
      }
      if (this.lastUi.left !== nextLeft) {
        this.hostEl.style.left = nextLeft
        this.lastUi.left = nextLeft
      }
      if (this.lastUi.right !== nextRight) {
        this.hostEl.style.right = nextRight
        this.lastUi.right = nextRight
      }
    }

    updateMenuPlacement() {
      if (!this.wrapEl || !this.barEl) return
      const barRect = this.barEl.getBoundingClientRect()
      const placement = globalThis.AdmPanelModel?.computeMenuPlacement
        ? globalThis.AdmPanelModel.computeMenuPlacement(
            barRect,
            { width: window.innerWidth, height: window.innerHeight },
            { width: 300, height: 340 },
          )
        : { openUp: false, alignLeft: false }
      this.wrapEl.classList.toggle("open-up", placement.openUp)
      this.wrapEl.classList.toggle("align-left", placement.alignLeft)
    }

    shouldTrack() {
      if (this.hiddenForSession) return false
      const count = this.mediaItems.size + (this.subtitleState.tracks?.length || 0)
      if (count <= 0) return false
      if (globalThis.AdmMediaFilter?.isPanelExcludedPage?.(location.href, this.mediaPanelSettings)) {
        return false
      }
      return true
    }

    attachObserver() {
      if (!this.mo || !document.body) return
      try {
        this.mo.observe(document.body, { childList: true, subtree: true })
      } catch {}
    }

    updateTrackingState() {
      const want = this.shouldTrack()
      if (want === this.trackingActive) return
      if (want) {
        this.trackingActive = true
        window.addEventListener("scroll", this._onViewportEvent, { passive: true, capture: true })
        window.addEventListener("resize", this._onViewportEvent, { passive: true })
        document.addEventListener("fullscreenchange", this._onViewportEvent)
        document.addEventListener("play", this._onViewportEvent, true)
        document.addEventListener("playing", this._onViewportEvent, true)
        document.addEventListener("loadedmetadata", this._onViewportEvent, true)
        document.addEventListener("pause", this._onViewportEvent, true)
        if (!this.mo && typeof MutationObserver === "function") {
          this.mo = new MutationObserver((mutations) => {
            if (this.moTimer) return
            let hasElementChange = false
            for (let i = 0; i < mutations.length; i++) {
              const m = mutations[i]
              if (m.target === this.hostEl) continue
              if (m.addedNodes.length > 0 || m.removedNodes.length > 0) {
                for (let j = 0; j < m.addedNodes.length; j++) {
                  if (m.addedNodes[j].nodeType === 1) {
                    hasElementChange = true
                    break
                  }
                }
                if (!hasElementChange) {
                  for (let j = 0; j < m.removedNodes.length; j++) {
                    if (m.removedNodes[j].nodeType === 1) {
                      hasElementChange = true
                      break
                    }
                  }
                }
                if (hasElementChange) break
              }
            }
            if (!hasElementChange) return
            this.moTimer = setTimeout(() => {
              this.moTimer = null
              this.scheduleRefreshPosition()
            }, 200)
          })
        }
        if (document.body) this.attachObserver()
        else document.addEventListener("DOMContentLoaded", this._onDomReady, { once: true })
      } else {
        this.trackingActive = false
        window.removeEventListener("scroll", this._onViewportEvent, true)
        window.removeEventListener("resize", this._onViewportEvent)
        document.removeEventListener("fullscreenchange", this._onViewportEvent)
        document.removeEventListener("play", this._onViewportEvent, true)
        document.removeEventListener("playing", this._onViewportEvent, true)
        document.removeEventListener("loadedmetadata", this._onViewportEvent, true)
        document.removeEventListener("pause", this._onViewportEvent, true)
        document.removeEventListener("DOMContentLoaded", this._onDomReady)
        if (this.mo) this.mo.disconnect()
        if (this.moTimer) {
          clearTimeout(this.moTimer)
          this.moTimer = null
        }
        if (this.rafId != null) {
          cancelAnimationFrame(this.rafId)
          this.rafId = null
        }
        this.rafScheduled = false
      }
    }

    scheduleRefreshPosition() {
      if (this.rafScheduled) return
      this.rafScheduled = true
      const run = () => {
        this.rafScheduled = false
        this.rafId = null
        this.flushPair()
        this.refreshPosition()
      }
      if (typeof requestAnimationFrame === "function") {
        this.rafId = requestAnimationFrame(run)
      } else {
        this.rafId = setTimeout(run, 16)
      }
    }

    scheduleMenuRender() {
      if (!this.menuOpen || this.menuRenderScheduled) return
      this.menuRenderScheduled = true
      queueMicrotask(() => {
        this.menuRenderScheduled = false
        if (this.menuOpen) this.renderMenu()
      })
    }

    flushPair() {
      if (!this.pairDirty) return
      this.pairDirty = false
      if (this.mediaItems.size > 1) {
        globalThis.AdmStreamPairing?.pairTabMediaEntries(this.mediaItems.values())
      }
    }

    pruneMediaItems() {
      if (this.mediaItems.size <= MAX_MEDIA_ITEMS) return
      for (const key of this.mediaItems.keys()) {
        if (this.mediaItems.size <= MAX_MEDIA_ITEMS) break
        if (key === this.selectedMediaUrl || key === this.userSelectedMediaUrl) continue
        this.mediaItems.delete(key)
        this.probeCache.delete(key)
      }
    }

    setProbeCache(url, result) {
      this.probeCache.set(url, result)
      if (this.probeCache.size > MAX_PROBE_CACHE) {
        this.probeCache.delete(this.probeCache.keys().next().value)
      }
    }

    addMedia(entry) {
      if (!entry || !entry.mediaUrl) return
      const prev = this.mediaItems.get(entry.mediaUrl)
      const merged = globalThis.AdmEnrichmentView
        ? globalThis.AdmEnrichmentView.mergeEnrichedMediaEntry(prev, entry)
        : prev
          ? { ...prev, ...entry }
          : entry
      const knownBlob = this.blobTracker?.getBlobForMediaUrl?.(merged.mediaUrl)
      if (knownBlob && !merged.boundBlobUrl) merged.boundBlobUrl = knownBlob
      this.mediaItems.set(entry.mediaUrl, merged)
      this.pruneMediaItems()
      this.pairDirty = true
      this.updateTrackingState()
      this.scheduleRefreshPosition()
      if (this.menuOpen) this.scheduleMenuRender()
    }

    bindBlobMedia(blobUrl, mediaUrl, mime) {
      if (!globalThis.AdmEnrichmentView?.syncBlobBindingToPanel(this, blobUrl, mediaUrl, mime)) return
      this.pairDirty = false // syncBlobBindingToPanel already paired
      this.scheduleRefreshPosition()
      if (this.activeMediaEl?.currentSrc === blobUrl) window.__adm_capture_enricher__?.schedule?.(true)
      if (this.menuOpen) this.scheduleMenuRender()
    }

    getActiveBoundUrls() {
      this.flushPair()
      const target = this.activeMediaEl?.isConnected
        ? this.activeMediaEl
        : this.findTargetMediaElement(this.mediaPanelSettings)
      return (
        globalThis.AdmActiveBinding?.resolveActiveBoundUrls(target, this.blobTracker, this.mediaItems.values())
          ?.matchedUrls || []
      )
    }

    applyEnrichment(payload) {
      if (!globalThis.AdmEnrichmentView?.applyEnrichmentToPanel(this, payload)) return
      this.pruneMediaItems()
      if (Array.isArray(payload?.enrichment?.preferredMediaUrls))
        this.preferredMediaUrls = payload.enrichment.preferredMediaUrls
      this.updateTrackingState()
      this.scheduleRefreshPosition()
      if (this.menuOpen) this.scheduleMenuRender()
    }

    setAutoBestQuality(val) {
      this.autoBestQuality = !!val
    }

    setSubtitles(state) {
      if (!state) return
      const tracks = Array.isArray(state.tracks) ? state.tracks : []
      if (tracks.length === 0 && (this.subtitleState.tracks?.length || 0) === 0) return
      this.subtitleState = {
        tracks,
        translationLanguages: Array.isArray(state.translationLanguages) ? state.translationLanguages : [],
        timedtextContext: state.timedtextContext || null,
        pageUrl: state.pageUrl || location.href,
        pageTitle: state.pageTitle || document.title,
      }
      this.updateTrackingState()
      this.scheduleRefreshPosition()
      if (this.menuOpen) this.scheduleMenuRender()
    }

    setSubtitlePreferences(prefs) {
      this.subtitlePreferences = prefs || null
      this.subRenderer?.applyPreferences(prefs)
    }

    setMediaPanelSettings(settings) {
      if (globalThis.AdmMediaFilter) {
        this.mediaPanelSettings = globalThis.AdmMediaFilter.normalizeMediaPanelSettings(settings)
      } else if (settings && typeof settings === "object") {
        this.mediaPanelSettings = settings
      }
      this.updateTrackingState()
      if (this.trackingActive || this.lastUi.visible) this.scheduleRefreshPosition()
    }

    hideForSession() {
      this.hiddenForSession = true
      this.closeMenu()
      this.updateTrackingState()
      if (this.hostEl && this.lastUi.visible) {
        this.hostEl.style.display = "none"
        this.lastUi.visible = false
      }
    }

    excludeCurrentSitePermanently() {
      const host = globalThis.AdmPanelModel?.extractHostForExclusion(location.href) || location.hostname
      this.hideForSession()
      if (host) {
        const list = Array.isArray(this.mediaPanelSettings?.excluded_domains)
          ? [...this.mediaPanelSettings.excluded_domains]
          : []
        if (!list.some((d) => String(d).toLowerCase() === host.toLowerCase())) {
          list.push(host)
          this.mediaPanelSettings = { ...this.mediaPanelSettings, excluded_domains: list }
        }
        chrome.runtime.sendMessage({ kind: "exclude_media_panel_domain", domain: host }).catch(() => {})
      }
    }

    showToast(text, isError = false) {
      if (!this.ensureMounted() || !this.toastEl) return
      this.toastEl.textContent = text
      this.toastEl.classList.toggle("error", !!isError)
      this.toastEl.classList.add("show")
      if (!this.lastUi.visible) {
        if (this.barEl) this.barEl.style.display = "none"
        this.applyFixedCoords(null, 16, 16)
        this.hostEl.style.display = "block"
      }
      if (this.toastTimer) clearTimeout(this.toastTimer)
      this.toastTimer = setTimeout(() => {
        this.toastEl?.classList.remove("show")
        if (!this.lastUi.visible && this.hostEl) {
          this.hostEl.style.display = "none"
          if (this.barEl) this.barEl.style.display = "inline-flex"
        }
      }, 3500)
    }

    closeMenu() {
      this.menuOpen = false
      this.menuEl?.classList.remove("open")
    }

    findTargetMediaElement(mediaPanelSettings = this.mediaPanelSettings) {
      const vLen = this.liveVideos.length
      const captureAudio = mediaPanelSettings?.capture_audio_players !== false
      const aLen = captureAudio ? this.liveAudios.length : 0
      if (vLen === 0 && aLen === 0) return null
      const elements = []
      for (let i = 0; i < vLen; i++) elements.push(this.liveVideos[i])
      for (let i = 0; i < aLen; i++) elements.push(this.liveAudios[i])
      if (globalThis.AdmPanelModel) {
        return globalThis.AdmPanelModel.pickTargetMediaElement(
          elements,
          { width: window.innerWidth, height: window.innerHeight },
          mediaPanelSettings,
          document.fullscreenElement,
        )
      }
      if (document.fullscreenElement) return null
      return (
        elements.find((el) => {
          const r = el.getBoundingClientRect()
          return el.tagName === "VIDEO" && r.width >= 160 && r.height >= 90
        }) || null
      )
    }

    refreshPosition() {
      const subCount = (this.subtitleState.tracks || []).length
      if (this.hiddenForSession || (this.mediaItems.size === 0 && subCount === 0)) {
        if (this.hostEl && this.lastUi.visible) {
          this.hostEl.style.display = "none"
          this.lastUi.visible = false
          this.closeMenu()
        }
        return
      }

      const target = this.findTargetMediaElement(this.mediaPanelSettings)
      const nextKey = target ? `${target.currentSrc || target.src || ""}` : ""
      const activeChanged = target !== this.activeMediaEl || (nextKey && nextKey !== this.activeVideoKey)
      this.activeMediaEl = target
      if (activeChanged) {
        this.activeVideoKey = nextKey
        this.userSelectedMediaUrl = null
        this.selectedMediaUrl = null
        if (target) window.__adm_capture_enricher__?.schedule?.(true)
      }

      const visible = globalThis.AdmPanelModel
        ? globalThis.AdmPanelModel.shouldShowPanel({
            pageUrl: location.href,
            mediaPanelSettings: this.mediaPanelSettings,
            hiddenForSession: this.hiddenForSession,
            hasTargetElement: Boolean(target) || isTopFrame,
            mediaCount: this.mediaItems.size + subCount,
          })
        : !this.hiddenForSession && (Boolean(target) || isTopFrame) && (this.mediaItems.size > 0 || subCount > 0)

      if (!visible) {
        if (this.hostEl && this.lastUi.visible) {
          this.hostEl.style.display = "none"
          this.lastUi.visible = false
          this.closeMenu()
        }
        return
      }

      if (!this.ensureMounted()) return
      if (this.barEl && this.barEl.style.display === "none") {
        this.barEl.style.display = "inline-flex"
      }
      if (!this.lastUi.visible) {
        this.hostEl.style.display = "block"
        this.lastUi.visible = true
      }
      if (!this.isDragging) {
        if (this.customPos) {
          const barRect = this.barEl?.getBoundingClientRect?.()
          const clamped = globalThis.AdmPanelModel?.clampPanelPosition
            ? globalThis.AdmPanelModel.clampPanelPosition(
                this.customPos,
                { width: barRect?.width || 120, height: barRect?.height || 32 },
                { width: window.innerWidth, height: window.innerHeight },
                8,
              )
            : this.customPos
          this.applyFixedCoords(clamped.left, clamped.top, null)
        } else if (target) {
          const rect = target.getBoundingClientRect()
          this.applyFixedCoords(null, Math.max(8, rect.top + 8), Math.max(8, window.innerWidth - rect.right + 8))
        } else {
          this.applyFixedCoords(null, 16, 16)
        }
      }
      if (this.menuOpen) this.updateMenuPlacement()

      const rawValues = Array.from(this.mediaItems.values())
      const presentation = globalThis.AdmMediaPresentation
      const effectiveValues = presentation
        ? rawValues.map((entry) => presentation.resolveSelectedEntryForPresentation(entry, this.probeCache))
        : rawValues
      const values = presentation ? presentation.filterVisibleMediaEntries(effectiveValues) : effectiveValues
      const ui = globalThis.AdmPanelModel?.computeFloatingButtonAppearance(values, this.subtitleState, t) || {
        allDrm: false,
        anyLive: false,
        text: `⬇ ADM (${values.length})`,
      }
      if (this.lastUi.allDrm !== ui.allDrm) {
        this.barBtn.classList.toggle("drm", ui.allDrm)
        this.lastUi.allDrm = ui.allDrm
      }
      const showLive = !ui.allDrm && ui.anyLive
      if (this.lastUi.anyLive !== showLive) {
        this.barBtn.classList.toggle("live", showLive)
        this.lastUi.anyLive = showLive
      }
      if (this.lastUi.text !== ui.text) {
        this.barBtn.textContent = ui.text
        this.lastUi.text = ui.text
      }
    }

    resolveSelectedEntry() {
      this.flushPair()
      return globalThis.AdmEnrichmentView?.resolveSelectedEntryForPanel
        ? globalThis.AdmEnrichmentView.resolveSelectedEntryForPanel(this)
        : { selectorItems: [], selected: null }
    }

    async onButtonClick() {
      if (this.menuOpen) {
        this.closeMenu()
        return
      }
      this.flushPair()
      this.refreshPosition()
      const { selectorItems, selected } = this.resolveSelectedEntry()
      const hasSubs = (this.subtitleState.tracks || []).length > 0
      if (!selected && !hasSubs) return
      if (selected && this.autoBestQuality && !selected.isDrmHint && selectorItems.length === 1 && !hasSubs) {
        this.startDownload(selected, null, selected.pageTitle, !!selected.isLive)
        return
      }
      this.menuOpen = true
      this.updateMenuPlacement()
      this.menuEl.classList.add("open")
      await this.renderMenu()
    }

    appendSubtitleSection(hasVideo) {
      this.ensureSubRenderer()?.renderInto(this.menuEl, {
        subtitleState: this.subtitleState,
        subtitlePreferences: this.subtitlePreferences,
        hasVideo,
        pageUrl: location.href,
        pageTitle: this.subtitleState.pageTitle || document.title,
      })
    }

    async renderMenu() {
      if (!this.menuEl) return
      const { selectorItems, selected } = this.resolveSelectedEntry()
      if (!selected) {
        this.menuEl.textContent = ""
        this.appendSubtitleSection(false)
        this.appendMenuFooter()
        return
      }
      const isManifest = globalThis.AdmMediaFilter
        ? globalThis.AdmMediaFilter.isManifestKind(selected.mediaKind)
        : selected.mediaKind === "hls" || selected.mediaKind === "dash"

      this.menuEl.textContent = ""
      this.appendStreamTabs(selectorItems, selected.mediaUrl)

      const bodyWrap = document.createElement("div")
      this.menuEl.appendChild(bodyWrap)

      let probeResult = this.probeCache.get(selected.mediaUrl) || null
      if (!probeResult && isManifest) {
        const statusDiv = document.createElement("div")
        statusDiv.className = "adm-status text-slate-400 text-[11px] px-2 py-1"
        statusDiv.textContent = t("panel_probing", "Probing media variants...")
        bodyWrap.appendChild(statusDiv)
        this.appendMenuFooter()
        try {
          const resp = await chrome.runtime.sendMessage({
            kind: "probe_media_for_panel",
            mediaUrl: selected.mediaUrl,
            pageUrl: selected.pageUrl || location.href,
            pageTitle: selected.pageTitle || document.title,
          })
          if (resp?.ok && resp.result) {
            probeResult = resp.result
            this.setProbeCache(selected.mediaUrl, probeResult)
            const stored = this.mediaItems.get(selected.mediaUrl)
            for (const target of [selected, stored]) {
              if (!target) continue
              if (typeof probeResult.is_live === "boolean") target.isLive = probeResult.is_live
              const duration = Number(probeResult.duration_secs)
              if (Number.isFinite(duration) && duration > 0) target.durationSeconds = duration
            }
            this.scheduleRefreshPosition()
            if (globalThis.AdmSubtitles) {
              const mSubs = globalThis.AdmSubtitles.mapManifestProbeSubtitles(probeResult)
              if (mSubs.length > 0) {
                this.subtitleState.tracks = globalThis.AdmSubtitles.mergeAndDeduplicateSubtitles(
                  this.subtitleState.tracks,
                  mSubs,
                  {},
                )
              }
            }
          }
        } catch {}
        if (!this.menuOpen || this.selectedMediaUrl !== selected.mediaUrl) return
        this.menuEl.textContent = ""
        this.appendStreamTabs(this.resolveSelectedEntry().selectorItems, selected.mediaUrl)
        this.menuEl.appendChild(bodyWrap)
      }

      const model = globalThis.AdmPanelModel
        ? globalThis.AdmPanelModel.buildPanelMenuModel(probeResult, selected)
        : {
            drmProtected: false,
            isLive: !!selected.isLive,
            isStandalone: !isManifest,
            suggestedTitle: selected.pageTitle || document.title,
            items: [{ label: selected.mediaUrl, manifestUrl: selected.mediaUrl, selection: null }],
          }

      bodyWrap.textContent = ""
      globalThis.AdmEnrichmentView?.appendEnrichedHeaderToMenu?.(bodyWrap, selected, model, t)
      if (model.drmProtected) {
        this.barBtn.classList.add("drm")
        this.lastUi.allDrm = true
        const drmDiv = document.createElement("div")
        drmDiv.className = "adm-drm text-red-300 text-xs px-2 py-1.5"
        drmDiv.textContent = model.drmMessage
        bodyWrap.appendChild(drmDiv)
        this.appendSubtitleSection(false)
        this.appendMenuFooter()
        return
      }

      if (model.isLive) {
        const banner = document.createElement("div")
        banner.className =
          "adm-live-banner flex items-center justify-between gap-1.5 bg-red-700/25 border border-red-600 rounded-md px-2 py-1.5 mb-1.5 text-[11px] text-red-200 font-semibold"
        banner.textContent = `🔴 ${t("panel_live_badge", "LIVE")} · ${t("panel_record_live", "Record Live")}`
        bodyWrap.appendChild(banner)
        if (model.liveAction && model.items.length > 1) {
          const liveBtn = document.createElement("button")
          liveBtn.type = "button"
          liveBtn.className =
            "adm-item live-primary w-full bg-red-600 hover:bg-red-700 text-white font-semibold border-0 rounded px-2 py-1.5 mb-1 text-xs cursor-pointer block text-center wrap-break-word"
          liveBtn.textContent = `🔴 ${t("panel_record_live", "Record Live")}`
          liveBtn.addEventListener("click", () => {
            this.startDownload(selected, null, model.suggestedTitle, true)
            this.closeMenu()
          })
          bodyWrap.appendChild(liveBtn)
        }
      }

      let chosenAudioId = model.audioTracks?.[0]?.id || null
      let chosenSubId = null

      if (model.audioTracks?.length > 1) {
        const audioSel = document.createElement("select")
        audioSel.className =
          "adm-select w-full mb-1.5 bg-slate-800 text-slate-50 border border-slate-700 rounded px-1.5 py-1 text-[11px]"
        for (const a of model.audioTracks) {
          const opt = document.createElement("option")
          opt.value = a.id
          opt.textContent = `${t("panel_audio_label", "Audio")}: ${a.label}`
          audioSel.appendChild(opt)
        }
        audioSel.addEventListener("change", () => {
          chosenAudioId = audioSel.value || null
        })
        bodyWrap.appendChild(audioSel)
      }

      if (model.subtitleTracks?.length > 0) {
        const subSel = document.createElement("select")
        subSel.className =
          "adm-select w-full mb-1.5 bg-slate-800 text-slate-50 border border-slate-700 rounded px-1.5 py-1 text-[11px]"
        const noneOpt = document.createElement("option")
        noneOpt.value = ""
        noneOpt.textContent = t("panel_subtitle_none", "Subtitle: None")
        subSel.appendChild(noneOpt)
        for (const st of model.subtitleTracks) {
          const opt = document.createElement("option")
          opt.value = st.id
          opt.textContent = `${t("panel_subtitle_label", "Subtitle")}: ${st.label}`
          subSel.appendChild(opt)
        }
        subSel.addEventListener("change", () => {
          chosenSubId = subSel.value || null
        })
        bodyWrap.appendChild(subSel)
      }

      for (const item of model.items) {
        const btn = document.createElement("button")
        btn.type = "button"
        btn.className =
          item.isLive && model.items.length === 1
            ? "adm-item live-primary w-full bg-red-600 hover:bg-red-700 text-white font-semibold border-0 rounded px-2 py-1.5 mb-1 text-xs cursor-pointer block text-center wrap-break-word"
            : "adm-item w-full text-left bg-transparent text-slate-200 hover:bg-slate-800 hover:text-sky-400 border-0 rounded px-2 py-1.5 text-xs cursor-pointer block wrap-break-word"
        btn.textContent =
          globalThis.AdmMediaPresentation?.formatPanelItemLabel?.(item, t) || item.label
        btn.addEventListener("click", () => {
          const attachments = this.subRenderer?.getCompanionAttachments(this.subtitlePreferences) || null
          const sel = item.selection
            ? item.isPairedSplit
              ? { ...item.selection, audio_url: chosenAudioId ?? "", subtitle_attachments: attachments }
              : {
                  ...item.selection,
                  audio_id: item.selection.audio_only ? item.selection.audio_id : chosenAudioId,
                  subtitle_id: item.selection.audio_only ? null : chosenSubId,
                  subtitle_attachments: item.selection.audio_only ? null : attachments,
                }
            : null
          this.startDownload(
            selected,
            sel,
            item.filename || model.suggestedTitle,
            Boolean(item.isLive || model.isLive),
            attachments,
          )
          this.closeMenu()
        })
        bodyWrap.appendChild(btn)
      }

      this.appendSubtitleSection(true)
      this.appendMenuFooter()
    }

    appendStreamTabs(selectorItems, activeUrl) {
      globalThis.AdmPanelModel?.appendStreamTabsToMenu(this.menuEl, selectorItems, activeUrl, t, (url) => {
        this.userSelectedMediaUrl = url
        this.selectedMediaUrl = url
        this.renderMenu()
      })
    }

    appendMenuFooter() {
      globalThis.AdmPanelModel?.appendPanelMenuFooter(
        this.menuEl,
        t,
        () => this.hideForSession(),
        () => this.excludeCurrentSitePermanently(),
        this.customPos ? () => this.resetCustomPosition() : null,
      )
    }

    startDownload(entry, selection, filenameOrTitle, isLive = false, subtitleAttachments = null) {
      chrome.runtime
        .sendMessage({
          kind: "popup_download_media",
          mediaUrl: entry.mediaUrl,
          mediaKind: entry.mediaKind,
          mime: entry.mime || null,
          sizeBytes: entry.sizeBytes ?? null,
          isLive: Boolean(isLive),
          pageUrl: entry.pageUrl || location.href,
          pageTitle: entry.pageTitle || document.title,
          filename: filenameOrTitle || entry.enrichedFilename || null,
          pairedAudioUrl: entry.pairedAudioUrl || null,
          ...globalThis.AdmEnrichmentView?.pickMediaDownloadExtras(entry),
          selection: selection || null,
          subtitleAttachments,
        })
        .then((resp) => {
          const fb = globalThis.AdmPanelModel?.formatDownloadFeedback(resp, isLive, t)
          if (resp?.downsubRecommended) {
            if (fb) this.showToast(fb.text, true)
            this.revealSubtitleFallback()
            return
          }
          if (fb) this.showToast(fb.text, fb.isError)
        })
        .catch((err) => {
          const fb = globalThis.AdmPanelModel?.formatDownloadFeedback({ ok: false, error: String(err) }, isLive, t)
          if (fb) this.showToast(fb.text, true)
        })
    }

    async revealSubtitleFallback() {
      if (this.subRenderer) this.subRenderer.highlightDownSub = true
      if (!this.menuEl) return
      if (!this.menuOpen) {
        this.menuOpen = true
        this.refreshPosition()
        this.updateMenuPlacement()
        this.menuEl.classList.add("open")
      }
      await this.renderMenu()
    }
  }

  // Only the top document owns the overlay so the bar can be dragged across the full viewport,
  // including when the actual <video> lives inside a cross-origin iframe.
  if (isTopFrame) window.__adm_floating_bar__ = new AdmMediaFloatingBar()
})()
