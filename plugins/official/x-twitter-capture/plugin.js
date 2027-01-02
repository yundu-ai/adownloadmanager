// Official ADM X / Twitter Video Capture (`official.x-twitter-capture`).
function clean(raw) {
  return String(raw ?? "")
    .replace(/\s+/g, " ")
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[.\s]+|[.\s]+$/g, "")
}

function stripXSuffix(raw) {
  return clean(
    String(raw ?? "")
      .replace(/\s*\/\s*(?:X|Twitter)$/i, "")
      .replace(/^\(\d+\)\s*/, ""),
  )
}

export function on_capture_enrich(req) {
  const fields = req?.fields || {}
  const rawAuthor = clean(fields.author).replace(/^@+/, "")
  const author = rawAuthor && rawAuthor.toLowerCase() !== "i" ? rawAuthor : ""
  const tweetId = clean(fields.tweet_id)
  const text = stripXSuffix(fields.text || req?.page_title)
  if (!author && !text && !tweetId) return null

  const parts = []
  if (author) parts.push(`@${author}`)
  if (text) parts.push(text)
  else if (tweetId) parts.push(tweetId)

  let stem = clean(parts.join(" - "))
  if (stem.length > 120) stem = stem.slice(0, 120).trim()
  if (!stem) return null

  const tags = ["x"]
  if (author) tags.push(author)
  const metadata = { platform: "x" }
  if (author) metadata.author = author
  if (tweetId) metadata.tweet_id = tweetId

  return { filename: `${stem}.mp4`, title: stem, tags, metadata }
}
