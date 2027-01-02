// Official ADM Facebook Reels & Watch Capture (`official.facebook-capture`).
function clean(raw) {
  return String(raw ?? "")
    .replace(/\s+/g, " ")
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[.\s]+|[.\s]+$/g, "")
}

function stripFacebookSuffix(raw) {
  return clean(
    String(raw ?? "")
      .replace(/^\(\d+\)\s*/, "")
      .replace(/\s*[-–—|·]\s*(?:Facebook|Watch).*$/i, "")
      .replace(/^Facebook$/i, ""),
  )
}

export function on_capture_enrich(req) {
  const fields = req?.fields || {}
  const videoId = clean(fields.video_id)
  const title = stripFacebookSuffix(fields.title || req?.page_title)
  if (!title && !videoId) return null

  let stem = clean(title || `facebook_${videoId}`)
  if (stem.length > 120) stem = stem.slice(0, 120).trim()
  if (!stem) return null

  const metadata = { platform: "facebook" }
  if (videoId) metadata.video_id = videoId

  return { filename: `${stem}.mp4`, title: stem, tags: ["facebook"], metadata }
}
