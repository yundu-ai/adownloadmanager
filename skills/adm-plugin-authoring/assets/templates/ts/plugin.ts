// ADM TypeScript plugin template (transpiled eagerly via oxc and executed in adm-daemon boa_engine sandbox).
// Zero external build toolchain and zero sensitive permissions required for capture enrichment.

import type { CaptureEnrichRequest, CaptureEnrichResponse } from "./adm-plugin"

interface PluginSettings {
  filename_template?: string
  max_filename_length?: number
}

function collapseWhitespace(text: unknown): string {
  return String(text ?? "")
    .replace(/[\r\n\t]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
}

function sanitizeFilenameSegment(text: unknown): string {
  return (
    collapseWhitespace(text)
      // oxlint-disable-next-line no-control-regex
      .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
      .replace(/\s+/g, " ")
      .replace(/^[.\s]+|[.\s]+$/g, "")
  )
}

function truncateChars(text: string, maxLen: number): string {
  const chars = Array.from(String(text ?? ""))
  if (chars.length <= maxLen) return text
  return chars
    .slice(0, maxLen)
    .join("")
    .replace(/[.\s\-_]+$/u, "")
}

export function on_capture_enrich(req: CaptureEnrichRequest): CaptureEnrichResponse | null {
  const settings: PluginSettings =
    typeof adm !== "undefined" && typeof adm.getSettings === "function" ? (adm.getSettings() as PluginSettings) : {}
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

  const metadata: Record<string, string> = {}
  if (author) metadata.author = author
  if (videoId) metadata.video_id = videoId

  const tags: string[] = []
  if (author) tags.push(author)

  return {
    filename: `${stem}.mp4`,
    title: stem,
    tags,
    metadata,
  }
}
