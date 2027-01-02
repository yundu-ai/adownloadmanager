function clean(raw) {
  return String(raw ?? "")
    .replace(/\s+/g, " ")
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[.\s]+|[.\s]+$/g, "")
}

function on_capture_enrich(req) {
  const fields = req.fields || {}
  const post = String(fields.post || "").match(/t\.me\/(?:s\/)?([\w]+)\/(\d+)/)
  const channel = clean(fields.channel || post?.[1])
  const message_id = clean(post?.[2] || fields.message_id)
  if (!channel || !message_id) return null
  const summary = clean(fields.summary)
  const title = [channel.slice(0, 40), message_id, summary.slice(0, 48)].filter(Boolean).join(" - ")
  return { filename: title + ".mp4", title, tags: ["telegram"], metadata: { platform: "telegram", channel, message_id } }
}

function can_handle_transfer(req) {
  const matches = /^https?:\/\/t\.me\/(?:s\/)?\w{2,}\/\d+\/?(?:[?#]|$)/i.test(req.url)
  return matches ? { can_handle: true, mode: "ytdlp" } : { can_handle: false }
}
