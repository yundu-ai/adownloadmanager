import { extractUrlsFromText } from './headers';

const ALLOWED_SCHEMES = new Set(['http:', 'https:', 'ftp:', 'ftps:']);

function isSupportedDownloadUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw.trim());
    return ALLOWED_SCHEMES.has(parsed.protocol.toLowerCase()) && Boolean(parsed.hostname);
  } catch {
    return false;
  }
}

function dedupeValidUrls(candidates: string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of candidates) {
    const trimmed = item.trim();
    if (!trimmed || !isSupportedDownloadUrl(trimmed)) continue;
    if (!seen.has(trimmed)) {
      seen.add(trimmed);
      out.push(trimmed);
    }
  }
  return out;
}

/** Parse RFC 2483 `text/uri-list` payload (ignoring `#` comment lines). */
export function parseUriList(uriList: string): string[] {
  if (!uriList) return [];
  const candidates: string[] = [];
  for (const rawLine of uriList.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#')) continue;
    candidates.push(line);
  }
  return dedupeValidUrls(candidates);
}

/** Decode minimal HTML entities inside extracted anchor `href` attributes. */
function decodeHtmlAttr(raw: string): string {
  return raw
    .replace(/&amp;/gi, '&')
    .replace(/&quot;/gi, '"')
    .replace(/&#39;/gi, "'")
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>');
}

/** Extract `http(s)/ftp(s)` URLs from HTML snippets dropped from a web browser. */
export function parseHtmlAnchorUrls(html: string): string[] {
  if (!html) return [];
  const candidates: string[] = [];
  const attrRe = /\b(?:href|src)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s>]+))/gi;
  let match: RegExpExecArray | null;
  while ((match = attrRe.exec(html)) !== null) {
    const raw = match[1] ?? match[2] ?? match[3] ?? '';
    if (raw) {
      candidates.push(decodeHtmlAttr(raw));
    }
  }
  return dedupeValidUrls(candidates);
}

/** Parse Windows `.url` (`[InternetShortcut]\nURL=...`) files. */
export function parseWindowsUrlFile(content: string): string[] {
  if (!content) return [];
  const candidates: string[] = [];
  for (const rawLine of content.split(/\r?\n/)) {
    const m = /^\s*URL\s*=\s*(.+?)\s*$/i.exec(rawLine);
    if (m?.[1]) {
      candidates.push(m[1]);
    }
  }
  if (candidates.length > 0) {
    return dedupeValidUrls(candidates);
  }
  return dedupeValidUrls(extractUrlsFromText(content));
}

/** Parse macOS `.webloc` XML/text plist shortcut files. */
export function parseMacWeblocFile(content: string): string[] {
  if (!content) return [];
  const candidates: string[] = [];
  const plistRe = /<key>\s*URL\s*<\/key>\s*<string>([^<]+)<\/string>/gi;
  let match: RegExpExecArray | null;
  while ((match = plistRe.exec(content)) !== null) {
    if (match[1]) {
      candidates.push(decodeHtmlAttr(match[1].trim()));
    }
  }
  if (candidates.length > 0) {
    return dedupeValidUrls(candidates);
  }
  return dedupeValidUrls(extractUrlsFromText(content));
}

/** Extract deduplicated download URLs from a dropped `.url`, `.webloc`, or `.txt` file. */
export function extractUrlsFromLinkFileContent(
  filenameOrPath: string,
  content: string,
): string[] {
  const lower = filenameOrPath.trim().toLowerCase();
  if (lower.endsWith('.url') || lower.endsWith('.desktop')) {
    return parseWindowsUrlFile(content);
  }
  if (lower.endsWith('.webloc')) {
    return parseMacWeblocFile(content);
  }
  return dedupeValidUrls(extractUrlsFromText(content));
}

/** Synchronously extract deduplicated URLs from a browser DragEvent's DataTransfer. */
export function extractUrlsFromDataTransfer(dt: Pick<DataTransfer, 'getData'>): string[] {
  const collected: string[] = [];
  const uriList = dt.getData('text/uri-list');
  if (uriList) {
    collected.push(...parseUriList(uriList));
  }
  const html = dt.getData('text/html');
  if (html) {
    collected.push(...parseHtmlAnchorUrls(html));
  }
  const plain = dt.getData('text/plain');
  if (plain) {
    collected.push(...extractUrlsFromText(plain));
  }
  return dedupeValidUrls(collected);
}

/** Build a normalized `file://` URI for HTML5 `DownloadURL` / `text/uri-list` drag-out. */
export function buildLocalFileUrl(filePath: string): string {
  const normalized = filePath.replace(/\\/g, '/');
  const prefix = normalized.startsWith('/') ? 'file://' : 'file:///';
  const encodedPath = normalized
    .split('/')
    .map((segment, idx) =>
      idx === 0 && /^[A-Za-z]:$/.test(segment) ? segment : encodeURIComponent(segment),
    )
    .join('/');
  return `${prefix}${encodedPath}`;
}

export function guessMimeTypeFromFilename(filename: string): string {
  const dot = filename.lastIndexOf('.');
  const ext = dot >= 0 ? filename.slice(dot + 1).toLowerCase() : '';
  switch (ext) {
    case 'mp4':
    case 'm4v':
      return 'video/mp4';
    case 'mkv':
      return 'video/x-matroska';
    case 'webm':
      return 'video/webm';
    case 'mp3':
      return 'audio/mpeg';
    case 'm4a':
    case 'aac':
      return 'audio/mp4';
    case 'flac':
      return 'audio/flac';
    case 'zip':
      return 'application/zip';
    case 'pdf':
      return 'application/pdf';
    case 'png':
      return 'image/png';
    case 'jpg':
    case 'jpeg':
      return 'image/jpeg';
    default:
      return 'application/octet-stream';
  }
}
