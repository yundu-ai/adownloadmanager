// ADM JavaScript plugin template (runs in adm-daemon boa_engine sandbox).
// Zero sensitive permissions required for capture enrichment.

function collapseWhitespace(text) {
  return String(text ?? "")
    .replace(/[\r\n\t]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
}

function sanitizeFilenameSegment(text) {
  return (
    collapseWhitespace(text)
      // oxlint-disable-next-line no-control-regex
      .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
      .replace(/\s+/g, " ")
      .replace(/^[.\s]+|[.\s]+$/g, "")
  )
}

function truncateChars(text, maxLen) {
  const chars = Array.from(String(text ?? ""))
  if (chars.length <= maxLen) return text
  return chars
    .slice(0, maxLen)
    .join("")
    .replace(/[.\s\-_]+$/u, "")
}

// oxlint-disable-next-line no-unused-vars -- invoked by the ADM host runtime
function on_capture_enrich(req) {
  const settings = typeof adm !== "undefined" && typeof adm.getSettings === "function" ? adm.getSettings() : {}
  const template =
    typeof settings.filename_template === "string" && settings.filename_template.trim()
      ? settings.filename_template.trim()
      : "{author} - {title}"
  let maxLen = Number(settings.max_filename_length)
  if (!Number.isFinite(maxLen) || maxLen < 24) maxLen = 120
  if (maxLen > 200) maxLen = 200

  const fields = req?.fields ?? {}
  const author = sanitizeFilenameSegment(fields.author)
  const title = sanitizeFilenameSegment(fields.title)
  const videoId = sanitizeFilenameSegment(fields.video_id)

  let stem = ""
  if (author && title) {
    stem = sanitizeFilenameSegment(
      template
        .replace(/\{author\}/g, author)
        .replace(/\{title\}/g, title)
        .replace(/\{video_id\}/g, videoId),
    )
  } else if (title) {
    stem = title
  } else if (author && videoId) {
    stem = sanitizeFilenameSegment(`${author} - ${videoId}`)
  } else if (req?.page_title) {
    stem = sanitizeFilenameSegment(req.page_title)
  }

  stem = truncateChars(stem, maxLen)
  if (!stem) {
    return null
  }

  const metadata = {}
  if (author) metadata.author = author
  if (videoId) metadata.video_id = videoId

  const tags = []
  if (author) tags.push(author)

  return {
    filename: `${stem}.mp4`,
    title: stem,
    tags,
    metadata,
  }
}
