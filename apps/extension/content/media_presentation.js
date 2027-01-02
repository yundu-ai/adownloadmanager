// Presentation helpers for live/VOD state, durations, and HLS fragment filtering.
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

  function resolveIsLive(probeResult, entry) {
    if (probeResult && typeof probeResult.is_live === "boolean") return probeResult.is_live
    return Boolean(entry?.isLive)
  }

  function resolveDurationSeconds(probeResult, entry) {
    const probed = Number(probeResult?.duration_secs)
    if (Number.isFinite(probed) && probed > 0) return probed
    const fallback = Number(entry?.durationSeconds)
    return Number.isFinite(fallback) && fallback > 0 ? fallback : null
  }

  function formatDurationLabel(seconds) {
    const value = Number(seconds)
    if (!Number.isFinite(value) || value <= 0) return ""
    const total = Math.round(value)
    const h = Math.floor(total / 3600)
    const m = Math.floor((total % 3600) / 60)
    const s = String(total % 60).padStart(2, "0")
    return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`
  }

  function isFragmentEntry(entry) {
    const kind = String(entry?.mediaKind || "").toLowerCase()
    return kind === "ts" || kind === "m2ts"
  }

  function filterVisibleMediaEntries(entries) {
    const list = Array.from(entries || []).filter((entry) => entry && entry.mediaUrl)
    const filterApi = getMediaFilterApi()
    const hasManifest = list.some((entry) => {
      const kind = String(entry.mediaKind || "").toLowerCase()
      return filterApi ? filterApi.isManifestKind(kind) : kind === "hls" || kind === "dash"
    })
    return hasManifest ? list.filter((entry) => !isFragmentEntry(entry)) : list
  }

  function resolveSelectedEntryForPresentation(entry, probeCache) {
    if (!entry) return entry
    const probeResult = probeCache?.get?.(entry.mediaUrl) || null
    if (!probeResult) return entry
    return {
      ...entry,
      isLive: resolveIsLive(probeResult, entry),
      durationSeconds: resolveDurationSeconds(probeResult, entry),
    }
  }

  function formatPanelItemLabel(item, t) {
    if (!item) return ""
    if (item.labelKey) {
      const fallback = item.labelKey === "panel_original_quality" ? "Original quality" : ""
      return typeof t === "function" ? t(item.labelKey, fallback) : item.label || fallback
    }
    return item.label || ""
  }

  const api = {
    resolveIsLive,
    resolveDurationSeconds,
    formatDurationLabel,
    filterVisibleMediaEntries,
    resolveSelectedEntryForPresentation,
    formatPanelItemLabel,
  }
  root.AdmMediaPresentation = api
  if (typeof module !== "undefined" && module.exports) module.exports = api
})(typeof globalThis !== "undefined" ? globalThis : self)
