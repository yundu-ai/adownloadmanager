function clean(raw) {
  return String(raw ?? "")
    .replace(/\s+/g, " ")
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[.\s]+|[.\s]+$/g, "")
}

function on_capture_enrich(req) {
  const fields = req.fields || {}
  const author = clean(fields.author)
  const note_id = clean(fields.note_id)
  const caption = clean(String(fields.title || req.page_title || "").replace(/\s*[-|–—]?\s*小红书.*$/, ""))
  if (!caption && !note_id) return null
  const title = [author.slice(0, 30), (caption || note_id).slice(0, 50)].filter(Boolean).join(" - ")
  return { filename: title + ".mp4", title, tags: ["rednote"], metadata: { platform: "rednote", author, note_id } }
}

function can_handle_transfer(req) {
  const matches = /^https?:\/\/(?:(?:[\w-]+\.)*xiaohongshu\.com\/(?:explore|red_video|discovery\/item)\/[a-z0-9]+|xhslink\.com\/[^/?#]+)/i.test(req.url)
  return matches ? { can_handle: true, mode: "ytdlp" } : { can_handle: false }
}
