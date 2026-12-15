// Isolated Shadow DOM floating selection download pill (Ticket 12).
// Pure helpers are exported for Node unit tests; DOM controller activates only in browser pages.
;(function (root) {
  const DEFAULT_MIN_LINKS = 2

  function t(key, fallback) {
    try {
      return chrome?.i18n?.getMessage?.(key) || fallback
    } catch {
      return fallback
    }
  }

  function shouldShowSelectionBubble({
    links,
    mediaPanelSettings,
    dismissed = false,
    minLinks = DEFAULT_MIN_LINKS,
  } = {}) {
    if (dismissed) return false
    if (mediaPanelSettings && mediaPanelSettings.show_selection_bubble === false) return false
    const threshold = Math.max(1, Number(minLinks) || DEFAULT_MIN_LINKS)
    return Array.isArray(links) && links.length >= threshold
  }

  function formatBubbleLabel(count, template) {
    const tpl = template || t("selection_bubble_download", "Download {count} links with ADM")
    return String(tpl).replace(/\{count\}|\$COUNT\$/g, String(count))
  }

  function computeBubblePosition(rect, viewport, bubbleSize = { width: 240, height: 36 }, margin = 8) {
    const vw = Math.max(200, Number(viewport?.width) || 1280)
    const vh = Math.max(120, Number(viewport?.height) || 720)
    const bw = Math.max(80, Number(bubbleSize?.width) || 240)
    const bh = Math.max(24, Number(bubbleSize?.height) || 36)
    const pad = Math.max(0, Number(margin) || 8)

    const rLeft = Number(rect?.left) || 0
    const rRight = Number(rect?.right) || rLeft
    const rTop = Number(rect?.top) || 0
    const rBottom = Number(rect?.bottom) || rTop

    const anchorCenterX = (rLeft + rRight) / 2
    const rawLeft = anchorCenterX - bw / 2
    const maxLeft = Math.max(pad, vw - bw - pad)
    const left = Math.min(Math.max(rawLeft, pad), maxLeft)

    const preferBelow = rBottom + 8
    const preferAbove = rTop - bh - 8
    const maxTop = Math.max(pad, vh - bh - pad)
    let top
    if (preferBelow + bh <= vh - pad) {
      top = preferBelow
    } else if (preferAbove >= pad) {
      top = preferAbove
    } else {
      top = Math.min(Math.max(preferBelow, pad), maxTop)
    }

    return { left: Math.round(left), top: Math.round(top) }
  }

  function buildSelectionSignature(links) {
    if (!Array.isArray(links) || links.length === 0) return ""
    return links.map((l) => l?.url || "").join("\n")
  }

  function getSelectionBoundingRect(sel) {
    if (!sel || sel.isCollapsed || sel.rangeCount === 0) return null
    let left = Infinity
    let top = Infinity
    let right = -Infinity
    let bottom = -Infinity
    for (let i = 0; i < sel.rangeCount; i++) {
      const range = sel.getRangeAt(i)
      const r = range.getBoundingClientRect?.()
      if (r && (r.width > 0 || r.height > 0)) {
        left = Math.min(left, r.left)
        top = Math.min(top, r.top)
        right = Math.max(right, r.right)
        bottom = Math.max(bottom, r.bottom)
      }
    }
    if (!Number.isFinite(left)) return null
    return { left, top, right, bottom, width: right - left, height: bottom - top }
  }

  const BUBBLE_STYLES = `
    :host { all: initial; }
    .adm-sel-pill {
      display: inline-flex;
      align-items: center;
      gap: 2px;
      background: #0f172a;
      color: #f8fafc;
      border: 1px solid #3b82f6;
      border-radius: 999px;
      box-shadow: 0 8px 24px rgba(15, 23, 42, 0.35);
      padding: 2px;
      font: 600 12px/1.2 system-ui, -apple-system, sans-serif;
      user-select: none;
    }
    .adm-sel-action {
      border: 0;
      background: #2563eb;
      color: #ffffff;
      border-radius: 999px;
      padding: 6px 12px;
      font: inherit;
      cursor: pointer;
      white-space: nowrap;
      display: inline-flex;
      align-items: center;
      gap: 6px;
    }
    .adm-sel-action:hover { background: #1d4ed8; }
    .adm-sel-close {
      border: 0;
      background: transparent;
      color: #94a3b8;
      width: 24px;
      height: 24px;
      border-radius: 999px;
      cursor: pointer;
      font: 700 14px/1 system-ui, sans-serif;
      display: inline-flex;
      align-items: center;
      justify-content: center;
    }
    .adm-sel-close:hover { background: #1e293b; color: #f8fafc; }
    .adm-sel-toast {
      position: fixed;
      right: 16px;
      bottom: 16px;
      background: #0f172a;
      color: #f8fafc;
      border: 1px solid #22c55e;
      border-radius: 8px;
      padding: 8px 12px;
      font: 500 12px/1.4 system-ui, -apple-system, sans-serif;
      box-shadow: 0 8px 24px rgba(15, 23, 42, 0.35);
      display: none;
    }
    .adm-sel-toast.err { border-color: #ef4444; color: #fecaca; }
    .adm-sel-toast.show { display: block; }
  `

  function isEditableTarget(el) {
    if (!el || el.nodeType !== 1) return false
    const tag = el.tagName
    return tag === "INPUT" || tag === "TEXTAREA" || el.isContentEditable === true
  }

  class AdmSelectionBubbleController {
    constructor() {
      this.mediaPanelSettings = root.AdmMediaFilter
        ? root.AdmMediaFilter.normalizeMediaPanelSettings(null)
        : { show_selection_bubble: true }
      this.currentLinks = []
      this.dismissedSig = ""
      this.debounceTimer = null
      this.toastTimer = null
      this.visible = false
      this.pointerDown = false
      this.scrollBound = false
      this._onScrollHide = () => {
        if (this.visible) this.hide(false)
      }
      this.hostEl = null
      this.pillEl = null
      this.actionBtn = null
      this.closeBtn = null
      this.toastEl = null

      this.bindEvents()
    }

    ensureMounted() {
      if (this.hostEl) {
        if (!this.hostEl.isConnected && document.documentElement) {
          document.documentElement.appendChild(this.hostEl)
        }
        return true
      }
      if (!document.documentElement) return false
      const host = document.createElement("adm-selection-bubble")
      host.style.cssText = "position:fixed;z-index:2147483647;left:0;top:0;display:none;pointer-events:auto;"
      const shadow = host.attachShadow({ mode: "open" })
      shadow.innerHTML = `
        <style>${BUBBLE_STYLES}</style>
        <div class="adm-sel-pill" role="dialog" aria-label="ADM Selection Download">
          <button class="adm-sel-action" type="button"></button>
          <button class="adm-sel-close" type="button">×</button>
        </div>
        <div class="adm-sel-toast" role="status"></div>
      `
      this.hostEl = host
      this.pillEl = shadow.querySelector(".adm-sel-pill")
      this.actionBtn = shadow.querySelector(".adm-sel-action")
      this.closeBtn = shadow.querySelector(".adm-sel-close")
      this.toastEl = shadow.querySelector(".adm-sel-toast")
      this.closeBtn.title = t("selection_bubble_dismiss", "Dismiss")

      this.actionBtn.addEventListener("click", (e) => {
        e.preventDefault()
        e.stopPropagation()
        const links = this.currentLinks.slice()
        this.hide(true)
        if (links.length === 0) return
        const pageTitle =
          (typeof window.__adm_extract_page_title__ === "function"
            ? window.__adm_extract_page_title__()
            : document.title) || ""
        chrome.runtime
          .sendMessage({
            kind: "open_bulk_picker_with_links",
            links,
            pageUrl: location.href,
            pageTitle,
          })
          .catch(() => {})
      })

      this.closeBtn.addEventListener("click", (e) => {
        e.preventDefault()
        e.stopPropagation()
        this.hide(true)
      })

      document.documentElement.appendChild(host)
      return true
    }

    setMediaPanelSettings(settings) {
      if (root.AdmMediaFilter) {
        this.mediaPanelSettings = root.AdmMediaFilter.normalizeMediaPanelSettings(settings)
      } else if (settings && typeof settings === "object") {
        this.mediaPanelSettings = settings
      }
      if (this.mediaPanelSettings?.show_selection_bubble === false) {
        this.hide(false)
      }
    }

    showToast(text, isError = false) {
      if (!text || !this.ensureMounted() || !this.toastEl) return
      this.toastEl.textContent = text
      this.toastEl.classList.toggle("err", !!isError)
      this.toastEl.classList.add("show")
      if (!this.visible) {
        this.pillEl.style.display = "none"
        this.hostEl.style.display = "block"
      }
      if (this.toastTimer) clearTimeout(this.toastTimer)
      this.toastTimer = setTimeout(() => {
        this.toastEl?.classList.remove("show")
        if (!this.visible && this.hostEl) {
          this.hostEl.style.display = "none"
          this.pillEl.style.display = "inline-flex"
        }
      }, 3200)
    }

    setScrollHideActive(active) {
      if (active === this.scrollBound) return
      this.scrollBound = active
      if (active) {
        window.addEventListener("scroll", this._onScrollHide, { passive: true, capture: true })
      } else {
        window.removeEventListener("scroll", this._onScrollHide, true)
      }
    }

    hide(rememberDismissed = false) {
      if (rememberDismissed && this.currentLinks.length > 0) {
        this.dismissedSig = buildSelectionSignature(this.currentLinks)
      }
      this.visible = false
      this.setScrollHideActive(false)
      this.currentLinks = []
      if (this.hostEl) {
        if (this.toastEl?.classList.contains("show")) {
          this.pillEl.style.display = "none"
        } else {
          this.hostEl.style.display = "none"
        }
      }
    }

    isInsideHost(ev) {
      if (!this.hostEl || !ev) return false
      if (ev.target === this.hostEl) return true
      const path = typeof ev.composedPath === "function" ? ev.composedPath() : []
      return path.includes(this.hostEl)
    }

    scheduleCheck() {
      if (this.debounceTimer) clearTimeout(this.debounceTimer)
      this.debounceTimer = setTimeout(() => {
        this.debounceTimer = null
        this.evaluateSelection()
      }, 180)
    }

    evaluateSelection() {
      if (this.mediaPanelSettings?.show_selection_bubble === false) {
        this.hide(false)
        return
      }
      if (isEditableTarget(document.activeElement)) {
        if (this.visible) this.hide(false)
        return
      }
      const sel = window.getSelection?.()
      if (!sel || sel.isCollapsed || sel.rangeCount === 0) {
        this.dismissedSig = ""
        if (this.visible) this.hide(false)
        return
      }
      const collector = window.__adm_collect_dom_links__
      const links = typeof collector === "function" ? collector("selection") : []
      const sig = buildSelectionSignature(links)
      if (sig && sig !== this.dismissedSig) {
        this.dismissedSig = ""
      }
      const allowed = shouldShowSelectionBubble({
        links,
        mediaPanelSettings: this.mediaPanelSettings,
        dismissed: Boolean(sig && sig === this.dismissedSig),
      })
      if (!allowed) {
        if (this.visible) this.hide(false)
        return
      }
      const rect = getSelectionBoundingRect(sel)
      if (!rect) {
        if (this.visible) this.hide(false)
        return
      }

      if (!this.ensureMounted()) return
      this.currentLinks = links
      this.actionBtn.textContent = `⬇ ${formatBubbleLabel(links.length)}`
      this.pillEl.style.display = "inline-flex"
      this.hostEl.style.display = "block"

      const measured = this.pillEl.getBoundingClientRect()
      const pos = computeBubblePosition(
        rect,
        { width: window.innerWidth, height: window.innerHeight },
        { width: measured.width || 240, height: measured.height || 36 },
        8,
      )
      this.hostEl.style.left = `${pos.left}px`
      this.hostEl.style.top = `${pos.top}px`
      this.visible = true
      this.setScrollHideActive(true)
    }

    bindEvents() {
      const onPossibleSelection = (ev) => {
        if (this.mediaPanelSettings?.show_selection_bubble === false) return
        if (this.isInsideHost(ev)) return
        if (isEditableTarget(ev?.target) || isEditableTarget(document.activeElement)) return
        const sel = window.getSelection?.()
        if (!sel || sel.isCollapsed) {
          if (this.debounceTimer) {
            clearTimeout(this.debounceTimer)
            this.debounceTimer = null
          }
          this.dismissedSig = ""
          if (this.visible) this.hide(false)
          return
        }
        this.scheduleCheck()
      }

      document.addEventListener(
        "mousedown",
        (ev) => {
          this.pointerDown = true
          if (this.visible && !this.isInsideHost(ev)) {
            this.hide(false)
          }
        },
        true,
      )
      document.addEventListener(
        "mouseup",
        (ev) => {
          this.pointerDown = false
          onPossibleSelection(ev)
        },
        true,
      )
      document.addEventListener(
        "keyup",
        (ev) => {
          if (ev.key === "Escape") {
            if (this.visible) this.hide(true)
            return
          }
          if (
            ev.shiftKey ||
            ev.ctrlKey ||
            ev.metaKey ||
            ev.key === "Shift" ||
            ev.key === "a" ||
            ev.key === "A" ||
            String(ev.key || "").startsWith("Arrow")
          ) {
            onPossibleSelection(ev)
          }
        },
        true,
      )
      document.addEventListener(
        "selectionchange",
        (ev) => {
          if (this.pointerDown) return
          onPossibleSelection(ev)
        },
        true,
      )
      document.addEventListener(
        "keydown",
        (ev) => {
          if (ev.key === "Escape" && this.visible) {
            this.hide(true)
          }
        },
        true,
      )
    }
  }

  const api = {
    DEFAULT_MIN_LINKS,
    shouldShowSelectionBubble,
    formatBubbleLabel,
    computeBubblePosition,
    buildSelectionSignature,
  }

  root.AdmSelectionBubble = api
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api
  }

  if (
    typeof window !== "undefined" &&
    typeof document !== "undefined" &&
    typeof document.createElement === "function" &&
    !window.__adm_selection_bubble_init__
  ) {
    window.__adm_selection_bubble_init__ = true
    window.__adm_selection_bubble__ = new AdmSelectionBubbleController()
  }
})(typeof globalThis !== "undefined" ? globalThis : self)
