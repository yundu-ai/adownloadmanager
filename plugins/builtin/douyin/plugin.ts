// Official ADM built-in Douyin plugin (`builtin.douyin`).
// Zero sensitive permissions; derives filenames from active video author + caption + video_id
// (never falls back to HTML <head><title>) and preserves the video's native container extension.

import type {
  CaptureEnrichRequest,
  CaptureEnrichResponse,
  CaptureMediaCandidate,
} from "../../../schemas/plugin/adm-plugin"

interface DouyinSettings {
  filename_template?: string
  strip_hashtags?: boolean
  strip_at_prefix?: boolean
  append_video_id?: boolean
  max_filename_length?: number
}

const MIME_TO_EXT: Record<string, string> = {
  "video/mp4": "mp4",
  "video/x-m4v": "m4v",
  "video/webm": "webm",
  "video/x-matroska": "mkv",
  "video/x-flv": "flv",
  "video/quicktime": "mov",
  "video/mp2t": "ts",
  "video/x-msvideo": "avi",
  "video/avi": "avi",
  "video/ogg": "ogv",
  "video/3gpp": "3gp",
  "audio/mp4": "m4a",
  "audio/x-m4a": "m4a",
  "audio/mpeg": "mp3",
  "audio/mp3": "mp3",
  "audio/webm": "webm",
  "audio/ogg": "ogg",
  "audio/opus": "opus",
  "audio/aac": "aac",
  "audio/flac": "flac",
  "audio/wav": "wav",
}

const DIRECT_MEDIA_EXTS: Record<string, string> = {
  mp4: "mp4",
  m4v: "m4v",
  m4s: "mp4",
  webm: "webm",
  mkv: "mkv",
  flv: "flv",
  mov: "mov",
  ts: "ts",
  m2ts: "ts",
  avi: "avi",
  ogv: "ogv",
  "3gp": "3gp",
  m4a: "m4a",
  mp3: "mp3",
  aac: "aac",
  ogg: "ogg",
  opus: "opus",
  flac: "flac",
  wav: "wav",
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

function stripPlatformSuffix(text: string): string {
  let cleaned = collapseWhitespace(text)
  cleaned = cleaned.replace(/\s*[-–—|·]\s*抖音.*$/u, "")
  cleaned = cleaned.replace(/\s*[-–—|·]\s*TikTok.*$/iu, "")
  cleaned = cleaned.replace(/^抖音\s*[-–—|·]?\s*记录美好生活.*$/u, "")
  cleaned = cleaned.replace(/^(?:抖音|TikTok)$/iu, "")
  return cleaned.trim()
}

function cleanAuthor(raw: unknown, stripAtPrefix: boolean): string {
  let text = collapseWhitespace(raw)
  if (!text) return ""
  if (stripAtPrefix) {
    text = text.replace(/^[@＠]+/u, "").trim()
  }
  return sanitizeFilenameSegment(text)
}

function cleanDescription(raw: unknown, stripHashtags: boolean): string {
  let text = collapseWhitespace(raw)
  if (!text) return ""
  if (stripHashtags) {
    text = text.replace(/#[^\s#]+/gu, " ")
  }
  text = text.replace(/(?:\.\.\.|…)?\s*(?:展开|收起)\s*$/u, "")
  text = stripPlatformSuffix(text)
  return sanitizeFilenameSegment(text)
}

function extractVideoIdFromUrl(pageUrl: unknown): string {
  const url = String(pageUrl ?? "")
  const modalMatch = url.match(/[?&]modal_id=(\d+)/)
  if (modalMatch?.[1]) return modalMatch[1]
  const pathMatch = url.match(/\/(?:video|note)\/(\d+)/)
  if (pathMatch?.[1]) return pathMatch[1]
  return ""
}

function truncateChars(text: string, maxLen: number): string {
  const chars = Array.from(String(text ?? ""))
  if (chars.length <= maxLen) return text
  return chars
    .slice(0, maxLen)
    .join("")
    .replace(/[.\s\-_]+$/u, "")
}

function detectExtensionFromMedia(mediaList: readonly CaptureMediaCandidate[] | undefined): string {
  if (!Array.isArray(mediaList) || mediaList.length === 0) return ""
  let primary: CaptureMediaCandidate | undefined = mediaList[0]
  for (const item of mediaList) {
    if (!item || item.drm_protected) continue
    const mime = String(item.mime ?? "").toLowerCase()
    const kind = String(item.kind ?? "").toLowerCase()
    if (mime.startsWith("video/") || (kind && kind !== "m4a" && kind !== "mp3" && kind !== "aac")) {
      primary = item
      break
    }
  }
  if (!primary) return ""

  const mimeBase = String(primary.mime ?? "")
    .split(";")[0]
    .trim()
    .toLowerCase()
  if (mimeBase && MIME_TO_EXT[mimeBase]) return MIME_TO_EXT[mimeBase]

  const urlStr = String(primary.url ?? "")
  const mimeParam = urlStr.match(/[?&]mime_type=([^&]+)/i)
  if (mimeParam?.[1]) {
    let decodedMime = ""
    try {
      decodedMime = decodeURIComponent(mimeParam[1]).replace(/_/g, "/").toLowerCase()
    } catch {
      // Ignore malformed percent-encoding in query parameters.
    }
    if (decodedMime && MIME_TO_EXT[decodedMime]) return MIME_TO_EXT[decodedMime]
  }

  const pathOnly = urlStr.split("?")[0].split("#")[0]
  const extMatch = pathOnly.match(/\.([a-z0-9]{2,5})$/i)
  if (extMatch?.[1]) {
    const rawExt = extMatch[1].toLowerCase()
    if (DIRECT_MEDIA_EXTS[rawExt]) return DIRECT_MEDIA_EXTS[rawExt]
  }

  const kindLower = String(primary.kind ?? "")
    .trim()
    .toLowerCase()
  if (kindLower && DIRECT_MEDIA_EXTS[kindLower]) return DIRECT_MEDIA_EXTS[kindLower]

  return ""
}

export function on_capture_enrich(req: CaptureEnrichRequest): CaptureEnrichResponse | null {
  const settings: DouyinSettings =
    typeof adm !== "undefined" && typeof adm.getSettings === "function" ? (adm.getSettings() as DouyinSettings) : {}
  const template =
    typeof settings.filename_template === "string" && settings.filename_template.trim()
      ? settings.filename_template.trim()
      : "{author} - {description}"
  const stripHashtags = Boolean(settings.strip_hashtags)
  const stripAtPrefix = settings.strip_at_prefix !== false
  const appendVideoId = Boolean(settings.append_video_id)
  let maxLen = Number(settings.max_filename_length)
  if (!Number.isFinite(maxLen) || maxLen < 24) maxLen = 120
  if (maxLen > 200) maxLen = 200

  const fields = req?.fields ?? {}
  const author = cleanAuthor(fields.author, stripAtPrefix)
  const description = cleanDescription(fields.description, stripHashtags)
  const videoId = sanitizeFilenameSegment(fields.video_id || extractVideoIdFromUrl(req?.page_url))

  // Douyin naming relies strictly on video author + description (+ video_id fallback),
  // never falling back to generic HTML <head><title>.
  let stem = ""
  if (author && description) {
    stem = sanitizeFilenameSegment(
      template
        .replace(/\{author\}/g, author)
        .replace(/\{description\}/g, description)
        .replace(/\{video_id\}/g, videoId),
    )
  } else if (author && videoId) {
    stem = sanitizeFilenameSegment(`${author} - ${videoId}`)
  } else if (description) {
    stem = description
  } else if (author) {
    stem = author
  } else if (videoId) {
    stem = `douyin_${videoId}`
  }

  if (!stem) {
    return null
  }

  const shouldAppendId =
    Boolean(appendVideoId && videoId) && !template.includes("{video_id}") && !stem.includes(videoId)
  if (shouldAppendId) {
    const suffix = ` [${videoId}]`
    const suffixLen = Array.from(suffix).length
    const bodyBudget = Math.max(8, maxLen - suffixLen)
    stem = sanitizeFilenameSegment(`${truncateChars(stem, bodyBudget)}${suffix}`)
  } else {
    stem = truncateChars(stem, maxLen)
  }
  if (!stem) {
    return null
  }

  const isTiktok = /(?:^|\.)tiktok\.com$/i.test(
    (() => {
      try {
        return new URL(String(req?.page_url ?? "")).hostname
      } catch {
        return ""
      }
    })(),
  )
  const platform = isTiktok ? "tiktok" : "douyin"
  const metadata: Record<string, string> = { platform }
  if (author) metadata.author = author
  if (videoId) metadata.video_id = videoId

  const tags: string[] = [platform]
  if (author) tags.push(author)

  const preferredMediaUrls: string[] = []
  const videoUri = collapseWhitespace(fields.video_uri)
  if (videoUri && Array.isArray(req?.media)) {
    for (const item of req.media) {
      const mediaUrl = String(item?.url ?? "")
      if (mediaUrl && mediaUrl.includes(videoUri)) {
        preferredMediaUrls.push(mediaUrl)
      }
    }
  }

  const detectedExt = detectExtensionFromMedia(req?.media)
  const out: CaptureEnrichResponse = {
    filename: detectedExt ? `${stem}.${detectedExt}` : stem,
    title: stem,
    tags,
    metadata,
  }
  if (preferredMediaUrls.length > 0) {
    out.preferred_media_urls = preferredMediaUrls
  }
  return out
}
