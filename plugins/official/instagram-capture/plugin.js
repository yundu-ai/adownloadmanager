// Official ADM Instagram Reels & Posts Capture (`official.instagram-capture`).
function clean(raw) {
  return String(raw ?? "")
    .replace(/\s+/g, " ")
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[.\s]+|[.\s]+$/g, "")
}

function stripInstagramSuffix(raw) {
  return clean(
    String(raw ?? "")
      .replace(/\s*[-–—|·]\s*Instagram.*$/i, "")
      .replace(/^Instagram$/i, ""),
  )
}

export function on_capture_enrich(req) {
  const fields = req?.fields || {}
  const author = clean(fields.author).replace(/^@+/, "")
  const postId = clean(fields.post_id)
  const caption = stripInstagramSuffix(fields.caption || req?.page_title)
  if (!author && !caption && !postId) return null

  const parts = []
  if (author) parts.push(author)
  if (caption) parts.push(caption)
  else if (postId) parts.push(`reel_${postId}`)

  let stem = clean(parts.join(" - "))
  if (stem.length > 120) stem = stem.slice(0, 120).trim()
  if (!stem) return null

  const tags = ["instagram"]
  if (author) tags.push(author)
  const metadata = { platform: "instagram" }
  if (author) metadata.author = author
  if (postId) metadata.post_id = postId

  return { filename: `${stem}.mp4`, title: stem, tags, metadata }
}
