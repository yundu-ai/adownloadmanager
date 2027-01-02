// Official ADM YouTube Metadata & Chapter Resolver (`official.youtube-chapters`).
// Derives clean canonical filenames from YouTube player metadata & DOM fields,
// and normalizes youtu.be / shorts / live URLs into canonical watch URLs.

function collapseWhitespace(raw) {
  return String(raw ?? "")
    .replace(/\s+/g, " ")
    .trim()
}

function sanitizeSegment(raw) {
  return collapseWhitespace(raw)
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[.\s]+|[.\s]+$/g, "")
}

function stripYoutubeSuffix(raw) {
  return sanitizeSegment(
    collapseWhitespace(raw)
      .replace(/^\(\d+\)\s*/, "")
      .replace(/\s*[-–—|·]\s*YouTube$/i, ""),
  )
}

function extractVideoId(pageUrl) {
  const url = String(pageUrl ?? "")
  const vParam = url.match(/[?&]v=([A-Za-z0-9_-]{11})(?:&|#|$)/)
  if (vParam) return vParam[1]
  const pathMatch = url.match(/(?:youtu\.be\/|\/(?:shorts|live|embed)\/)([A-Za-z0-9_-]{11})(?:[/?#]|$)/)
  return pathMatch ? pathMatch[1] : ""
}

function extractIsoDate(raw) {
  const m = String(raw ?? "").match(/\b(\d{4}-\d{2}-\d{2})\b/)
  return m ? m[1] : ""
}

function detectContainerExt(mediaList) {
  if (!Array.isArray(mediaList)) return "mp4"
  for (const item of mediaList) {
    const kind = String(item?.kind ?? "").toLowerCase()
    if (kind === "webm") return "webm"
    if (kind === "m4a" || kind === "mp3") return kind
    if (kind === "mp4" || kind === "ytdlp") return "mp4"
    const mime = String(item?.mime ?? "").toLowerCase()
    if (mime.includes("webm")) return "webm"
    if (mime.includes("audio/mp4")) return "m4a"
    if (mime.includes("video/mp4")) return "mp4"
  }
  return "mp4"
}

export function on_capture_enrich(req) {
  const settings = adm.getSettings() || {}
  const includeChannel = settings.include_channel !== false
  const preferIsoDate = Boolean(settings.prefer_iso_date)
  const fields = req?.fields || {}

  const videoId = sanitizeSegment(fields.video_id) || extractVideoId(req?.page_url)
  const channel = sanitizeSegment(fields.channel)
  const rawTitle = sanitizeSegment(fields.title) || stripYoutubeSuffix(req?.page_title)
  const title = stripYoutubeSuffix(rawTitle)
  if (!title && !videoId) return null

  const parts = []
  const isoDate = preferIsoDate ? extractIsoDate(fields.publish_date) : ""
  if (isoDate) parts.push(`[${isoDate}]`)
  if (includeChannel && channel) parts.push(channel)
  parts.push(title || videoId)

  let stem = sanitizeSegment(parts.join(" - "))
  if (stem.length > 140) stem = stem.slice(0, 140).trim()
  if (!stem) return null

  const ext = detectContainerExt(req?.media)
  const tags = ["youtube"]
  if (channel) tags.push(channel)
  const metadata = { platform: "youtube" }
  if (videoId) metadata.video_id = videoId
  if (channel) metadata.channel = channel
  if (isoDate) metadata.publish_date = isoDate

  return {
    filename: `${stem}.${ext}`,
    title: stem,
    tags,
    metadata,
  }
}

export function on_resolve_url(req) {
  const url = String(req?.url ?? "")
  const videoId = extractVideoId(url)
  if (!videoId) return null
  const canonical = `https://www.youtube.com/watch?v=${videoId}`
  return {
    url: canonical,
    filename: `youtube_${videoId}.mp4`,
    metadata: { platform: "youtube", video_id: videoId },
  }
}
