import type { BatchDownloadItem } from '@/ipc/types';

export const DEFAULT_MAX_BATCH_ITEMS = 10_000;

type TemplatePart =
  | { kind: 'literal'; text: string }
  | { kind: 'range'; values: string[] };

const ASCII_DIGITS_RE = /^[0-9]+$/;

function parseRangeSpec(spec: string, maxItems: number): string[] {
  const trimmed = spec.trim();
  if (!trimmed) {
    throw new Error("empty range '[]'");
  }

  const colonIdx = trimmed.indexOf(':');
  const rangePart = (colonIdx >= 0 ? trimmed.slice(0, colonIdx) : trimmed).trim();
  const stepPart = colonIdx >= 0 ? trimmed.slice(colonIdx + 1).trim() : null;

  const dashIdx = rangePart.indexOf('-');
  if (dashIdx < 0) {
    throw new Error(`invalid range '[${trimmed}]': expected start-end`);
  }
  const startRaw = rangePart.slice(0, dashIdx).trim();
  const endRaw = rangePart.slice(dashIdx + 1).trim();
  if (!startRaw || !endRaw) {
    throw new Error(`invalid range '[${trimmed}]': missing start or end`);
  }

  let step = 1;
  if (stepPart !== null) {
    if (!ASCII_DIGITS_RE.test(stepPart)) {
      throw new Error(`invalid step '${stepPart}' in '[${trimmed}]' (must be >= 1)`);
    }
    const parsedStep = Number.parseInt(stepPart, 10);
    if (!Number.isSafeInteger(parsedStep) || parsedStep < 1) {
      throw new Error(`invalid step '${stepPart}' in '[${trimmed}]' (must be >= 1)`);
    }
    step = parsedStep;
  }

  // Numeric range with leading-zero width preservation.
  if (ASCII_DIGITS_RE.test(startRaw) && ASCII_DIGITS_RE.test(endRaw)) {
    const start = BigInt(startRaw);
    const end = BigInt(endRaw);
    if (start > end) {
      throw new Error(
        `reversed numeric range '[${trimmed}]': start (${startRaw}) > end (${endRaw})`,
      );
    }
    const stepBig = BigInt(step);
    const countBig = (end - start) / stepBig + 1n;
    if (countBig > BigInt(maxItems)) {
      throw new Error(
        `range '[${trimmed}]' expands to ${countBig.toString()} items, exceeding limit ${maxItems}`,
      );
    }
    const padWidth = startRaw.startsWith('0') && startRaw.length > 1 ? startRaw.length : 0;
    const out: string[] = [];
    for (let cur = start; cur <= end; cur += stepBig) {
      const s = cur.toString();
      out.push(padWidth > 0 ? s.padStart(padWidth, '0') : s);
    }
    return out;
  }

  // Single ASCII letter range (`[a-z]` or `[A-Z]`).
  if (startRaw.length === 1 && endRaw.length === 1) {
    const sc = startRaw.charCodeAt(0);
    const ec = endRaw.charCodeAt(0);
    const sameLower = sc >= 97 && sc <= 122 && ec >= 97 && ec <= 122;
    const sameUpper = sc >= 65 && sc <= 90 && ec >= 65 && ec <= 90;
    if (sameLower || sameUpper) {
      if (sc > ec) {
        throw new Error(`reversed letter range '[${trimmed}]'`);
      }
      const out: string[] = [];
      for (let cur = sc; cur <= ec; cur += step) {
        out.push(String.fromCharCode(cur));
      }
      return out;
    }
  }

  throw new Error(
    `invalid range '[${trimmed}]': expected digits (e.g. 001-100) or single-case letters (e.g. a-z)`,
  );
}

/**
 * Expand a Batch Pattern URL template containing `[start-end]` or `[start-end:step]`
 * numeric (preserving leading zeros) or single-letter ranges via Cartesian product.
 * Mirrors `crates/adm-ipc/src/batch_io.rs::expand_batch_pattern`.
 */
export function expandBatchPattern(
  template: string,
  maxItems = DEFAULT_MAX_BATCH_ITEMS,
): string[] {
  const input = template.trim();
  if (!input) {
    throw new Error('batch pattern cannot be empty');
  }
  const cap = Math.max(1, Math.floor(maxItems));
  const parts: TemplatePart[] = [];
  let cursor = 0;
  let hasRange = false;

  while (cursor < input.length) {
    const ch = input[cursor];
    if (ch === '[') {
      const closeIdx = input.indexOf(']', cursor + 1);
      if (closeIdx < 0) {
        throw new Error(`unclosed '[' at offset ${cursor}`);
      }
      const spec = input.slice(cursor + 1, closeIdx);
      const values = parseRangeSpec(spec, cap);
      hasRange = true;
      parts.push({ kind: 'range', values });
      cursor = closeIdx + 1;
    } else if (ch === ']') {
      throw new Error(`unexpected ']' at offset ${cursor}`);
    } else {
      let nextBracket = input.length;
      const nextOpen = input.indexOf('[', cursor);
      const nextClose = input.indexOf(']', cursor);
      if (nextOpen >= 0 && nextOpen < nextBracket) nextBracket = nextOpen;
      if (nextClose >= 0 && nextClose < nextBracket) nextBracket = nextClose;
      parts.push({ kind: 'literal', text: input.slice(cursor, nextBracket) });
      cursor = nextBracket;
    }
  }

  if (!hasRange) {
    return [input];
  }

  // Guard Cartesian cardinality before allocating.
  let total = 1;
  for (const part of parts) {
    if (part.kind === 'range') {
      total *= part.values.length;
      if (!Number.isSafeInteger(total) || total > cap) {
        throw new Error(`batch expansion exceeds maximum limit of ${cap} items`);
      }
    }
  }

  let acc = [''];
  for (const part of parts) {
    if (part.kind === 'literal') {
      acc = acc.map((prefix) => prefix + part.text);
    } else {
      const next: string[] = [];
      for (const prefix of acc) {
        for (const val of part.values) {
          next.push(prefix + val);
        }
      }
      acc = next;
    }
  }
  return acc;
}

export function tryExpandBatchPattern(
  template: string,
  maxItems = DEFAULT_MAX_BATCH_ITEMS,
): { urls: string[]; error: string | null } {
  try {
    return { urls: expandBatchPattern(template, maxItems), error: null };
  } catch (err) {
    return {
      urls: [],
      error: err instanceof Error ? err.message : String(err),
    };
  }
}

export function parseTxtUrls(content: string): BatchDownloadItem[] {
  const out: BatchDownloadItem[] = [];
  for (const rawLine of content.split(/\r?\n/)) {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const lower = trimmed.toLowerCase();
    if (
      lower.startsWith('http://') ||
      lower.startsWith('https://') ||
      lower.startsWith('ftp://') ||
      lower.startsWith('ftps://')
    ) {
      out.push({ url: trimmed });
    }
  }
  return out;
}

export function serializeTxtUrls(items: BatchDownloadItem[]): string {
  let out = '';
  for (const item of items) {
    const u = item.url.trim();
    if (u) {
      out += `${u}\n`;
    }
  }
  return out;
}

export function parseEf2(content: string): BatchDownloadItem[] {
  const entries: BatchDownloadItem[] = [];
  let inBlock = false;
  let current: BatchDownloadItem = { url: '' };
  let currentHeaders: Record<string, string> = {};

  const lines = content.split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i].trim();
    if (!line) continue;

    if (line === '<') {
      if (inBlock) {
        throw new Error(`nested '<' at line ${i + 1}`);
      }
      inBlock = true;
      current = { url: '' };
      currentHeaders = {};
      continue;
    }

    if (line === '>') {
      if (!inBlock) {
        throw new Error(`unexpected '>' at line ${i + 1}`);
      }
      inBlock = false;
      if (current.url) {
        if (Object.keys(currentHeaders).length > 0) {
          current.headers = currentHeaders;
        }
        entries.push(current);
      }
      current = { url: '' };
      currentHeaders = {};
      continue;
    }

    if (!inBlock) continue;

    if (!current.url) {
      current.url = line;
      continue;
    }

    const colonIdx = line.indexOf(':');
    if (colonIdx > 0) {
      const rawKey = line.slice(0, colonIdx).trim();
      const val = line.slice(colonIdx + 1).trim();
      if (!val) continue;
      switch (rawKey.toLowerCase()) {
        case 'referer':
          current.referer = val;
          break;
        case 'cookie':
        case 'cookies':
          current.cookies = val;
          break;
        case 'user-agent':
          current.user_agent = val;
          break;
        case 'username':
        case 'user':
          current.username = val;
          break;
        case 'password':
        case 'pass':
          current.password = val;
          break;
        case 'description':
          current.description = val;
          break;
        case 'filename':
          current.filename = val;
          break;
        default:
          currentHeaders[rawKey] = val;
          break;
      }
    }
  }

  if (inBlock) {
    throw new Error("unterminated '<' block in .ef2 file");
  }
  return entries;
}

export function serializeEf2(items: BatchDownloadItem[]): string {
  let out = '';
  for (const item of items) {
    const u = item.url.trim();
    if (!u) continue;
    out += `<\n${u}\n`;
    if (item.filename?.trim()) out += `filename: ${item.filename.trim()}\n`;
    if (item.referer?.trim()) out += `referer: ${item.referer.trim()}\n`;
    if (item.cookies?.trim()) out += `cookie: ${item.cookies.trim()}\n`;
    if (item.user_agent?.trim()) out += `User-Agent: ${item.user_agent.trim()}\n`;
    if (item.username?.trim()) out += `username: ${item.username.trim()}\n`;
    if (item.password?.trim()) out += `password: ${item.password.trim()}\n`;
    if (item.description?.trim()) out += `description: ${item.description.trim()}\n`;
    out += '>\n';
  }
  return out;
}

export function parseImportFile(
  content: string,
  filenameHint?: string,
): BatchDownloadItem[] {
  const isEf2Ext = filenameHint ? filenameHint.toLowerCase().endsWith('.ef2') : false;
  const looksEf2 = content.split(/\r?\n/).some((l) => l.trim() === '<');
  if (isEf2Ext || looksEf2) {
    return parseEf2(content);
  }
  return parseTxtUrls(content);
}
