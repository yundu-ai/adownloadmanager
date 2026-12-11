/** Parse multiline `Key: Value` HTTP headers into a key-value record. */
export function parseHeadersText(text: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#')) continue;
    const idx = line.indexOf(':');
    if (idx <= 0) continue;
    const key = line.slice(0, idx).trim();
    const val = line.slice(idx + 1).trim();
    if (key) {
      out[key] = val;
    }
  }
  return out;
}

/** Serialize headers to sorted `Key: Value` lines for editing in forms. */
export function serializeHeadersText(
  headers: Record<string, string>,
  options: { excludeReferer?: boolean } = {},
): string {
  return Object.entries(headers)
    .filter(([k]) => !(options.excludeReferer && k.toLowerCase() === 'referer'))
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([k, v]) => `${k}: ${v}`)
    .join('\n');
}

/** Encode HTTP Basic Authentication credentials safely with UTF-8 support. */
export function encodeBasicAuthHeader(username: string, password: string): string {
  const raw = `${username}:${password}`;
  const bytes = new TextEncoder().encode(raw);
  let binary = '';
  for (const b of bytes) {
    binary += String.fromCharCode(b);
  }
  return `Basic ${btoa(binary)}`;
}

/** Extract deduplicated HTTP/HTTPS/FTP URLs from raw clipboard or pasted text. */
export function extractUrlsFromText(text: string): string[] {
  const matches = text.match(/(?:https?|ftp):\/\/[^\s"'<>()[\]]+/gi);
  if (!matches) return [];
  const seen = new Set<string>();
  const urls: string[] = [];
  for (const raw of matches) {
    const cleaned = raw.replace(/[.,;:!?]+$/, '');
    if (cleaned && !seen.has(cleaned)) {
      seen.add(cleaned);
      urls.push(cleaned);
    }
  }
  return urls;
}

/** Detect whether a URL points to a `.zip` archive (ignoring query/fragment). */
export function isZipLikeUrl(url: string): boolean {
  const trimmed = url.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    return parsed.pathname.toLowerCase().endsWith('.zip');
  } catch {
    return /\.zip(?:$|[?#])/i.test(trimmed);
  }
}
