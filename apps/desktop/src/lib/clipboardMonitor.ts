import { useEffect, useRef } from 'react';
import { sendIpcCommand } from '@/ipc/dispatch';
import { extractUrlsFromText } from '@/lib/headers';
import { readClipboardText } from '@/lib/tauriBridge';
import { useSettingsStore } from '@/stores/settings';

export const DEFAULT_MAX_SEEN_CLIPBOARD_URLS = 512;
export const DEFAULT_CLIPBOARD_POLL_MS = 650;

const SUPPORTED_SCHEMES = new Set(['http:', 'https:', 'ftp:', 'ftps:']);

function globToRegExp(pattern: string): RegExp {
  const escaped = pattern.replace(/[.+^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`^${escaped.replace(/\*/g, '.*').replace(/\?/g, '.')}$`);
}

function matchesDomainPattern(host: string, pattern: string): boolean {
  const h = host.trim().replace(/\.$/, '').toLowerCase();
  const p = pattern.trim().replace(/\.$/, '').toLowerCase();
  if (!h || !p) return false;
  if (p === '*') return true;
  if (p.startsWith('*.')) {
    const suffix = p.slice(2);
    if (!suffix) return false;
    return h.length > suffix.length && h.endsWith(`.${suffix}`);
  }
  return h === p;
}

/**
 * Match a URL against exact domains, subdomain wildcards (`*.corp.local`),
 * full scheme+path wildcards (`https://host/path/*.zip`), host+path wildcards
 * (`*.example.com/private/*`), path-only (`/secret/*`), or any-host (`*\/ads/*.mp4`).
 */
export function matchesUrlWildcard(urlStr: string, pattern: string): boolean {
  const rawUrl = urlStr.trim();
  const p = pattern.trim();
  if (!rawUrl || !p) return false;

  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    return false;
  }
  if (p === '*') return true;

  const host = parsed.hostname.toLowerCase();
  if (!p.includes('/') && !p.includes('://')) {
    return matchesDomainPattern(host, p);
  }

  const originAndPath = `${parsed.protocol.toLowerCase()}//${parsed.host.toLowerCase()}${parsed.pathname}`;
  const originAndPathWithSearch = `${originAndPath}${parsed.search}`;

  const schemeIdx = p.indexOf('://');
  if (schemeIdx > 0) {
    const afterScheme = p.slice(schemeIdx + 3);
    const pathSlash = afterScheme.indexOf('/');
    const normalized =
      pathSlash >= 0
        ? p.slice(0, schemeIdx + 3 + pathSlash).toLowerCase() + afterScheme.slice(pathSlash)
        : p.toLowerCase();
    const re = globToRegExp(normalized);
    return re.test(originAndPath) || re.test(originAndPathWithSearch);
  }

  if (p.startsWith('/')) {
    const re = globToRegExp(p);
    return re.test(parsed.pathname) || re.test(`${parsed.pathname}${parsed.search}`);
  }

  if (p.startsWith('*/')) {
    const re = globToRegExp(p);
    return (
      re.test(originAndPath) ||
      re.test(originAndPathWithSearch) ||
      re.test(parsed.pathname) ||
      re.test(`${parsed.pathname}${parsed.search}`)
    );
  }

  const slashIdx = p.indexOf('/');
  const hostPat = p.slice(0, slashIdx).trim();
  const pathPat = p.slice(slashIdx);
  const hostMatched =
    hostPat.includes('*') && !hostPat.startsWith('*.') && hostPat !== '*'
      ? globToRegExp(hostPat.toLowerCase()).test(host)
      : matchesDomainPattern(host, hostPat);
  if (!hostMatched) return false;

  const pathRe = globToRegExp(pathPat);
  return pathRe.test(parsed.pathname) || pathRe.test(`${parsed.pathname}${parsed.search}`);
}

export function isExcludedUrl(urlStr: string, excludedPatterns: string[]): boolean {
  if (!urlStr || excludedPatterns.length === 0) return false;
  return excludedPatterns.some((pat) => matchesUrlWildcard(urlStr, pat));
}

export function extractUrlExtension(rawUrl: string): string | null {
  let parsed: URL;
  try {
    parsed = new URL(rawUrl.trim());
  } catch {
    return null;
  }
  if (!SUPPORTED_SCHEMES.has(parsed.protocol.toLowerCase()) || !parsed.hostname) {
    return null;
  }
  const segments = parsed.pathname.split('/').filter(Boolean);
  const last = segments[segments.length - 1];
  if (!last) return null;
  const dot = last.lastIndexOf('.');
  if (dot <= 0 || dot + 1 >= last.length) return null;
  const ext = last.slice(dot + 1);
  return /^[a-zA-Z0-9]+$/.test(ext) ? ext.toLowerCase() : null;
}

export interface ClipboardMonitorConfig {
  enabled: boolean;
  captureExtensions: string[];
  excludedDomains: string[];
}

export interface ClipboardUrlMonitorOptions {
  readClipboard?: () => Promise<string | null>;
  onOfferUrl: (url: string) => void;
  maxSeenEntries?: number;
}

export class ClipboardUrlMonitor {
  private readonly readClipboard: () => Promise<string | null>;
  private readonly onOfferUrl: (url: string) => void;
  private readonly maxSeenEntries: number;
  private wasEnabled = false;
  private lastSeenRaw: string | null = null;
  private seenUrls = new Set<string>();
  private polling = false;

  constructor(options: ClipboardUrlMonitorOptions) {
    this.readClipboard = options.readClipboard ?? readClipboardText;
    this.onOfferUrl = options.onOfferUrl;
    this.maxSeenEntries = Math.max(
      1,
      options.maxSeenEntries ?? DEFAULT_MAX_SEEN_CLIPBOARD_URLS,
    );
  }

  private rememberUrl(url: string): void {
    if (this.seenUrls.has(url)) return;
    while (this.seenUrls.size >= this.maxSeenEntries) {
      const oldest = this.seenUrls.values().next().value;
      if (oldest === undefined) break;
      this.seenUrls.delete(oldest);
    }
    this.seenUrls.add(url);
  }

  /** Evaluate newly observed clipboard text and emit matching non-excluded URLs. */
  evaluateText(text: string, config: Omit<ClipboardMonitorConfig, 'enabled'>): string[] {
    const trimmed = text.trim();
    if (!trimmed || this.lastSeenRaw === trimmed) {
      return [];
    }
    this.lastSeenRaw = trimmed;

    const normalizedExts = new Set(
      config.captureExtensions
        .map((e) => e.trim().replace(/^\./, '').toLowerCase())
        .filter(Boolean),
    );
    const allowAllExtensions = normalizedExts.has('*');
    if (normalizedExts.size === 0) {
      return [];
    }

    const matched: string[] = [];
    for (const url of extractUrlsFromText(trimmed)) {
      if (this.seenUrls.has(url)) continue;
      if (isExcludedUrl(url, config.excludedDomains)) continue;
      const ext = extractUrlExtension(url);
      if (!allowAllExtensions && (!ext || !normalizedExts.has(ext))) {
        continue;
      }
      this.rememberUrl(url);
      matched.push(url);
    }
    return matched;
  }

  async pollOnce(config: ClipboardMonitorConfig): Promise<string[]> {
    if (!config.enabled) {
      this.wasEnabled = false;
      this.lastSeenRaw = null;
      return [];
    }
    if (this.polling) return [];
    this.polling = true;
    try {
      const text = await this.readClipboard();
      if (text === null) return [];

      // Seed initial baseline upon enabling so pre-existing clipboard contents never fire.
      if (!this.wasEnabled) {
        this.wasEnabled = true;
        this.lastSeenRaw = text.trim();
        return [];
      }

      const urls = this.evaluateText(text, config);
      for (const url of urls) {
        this.onOfferUrl(url);
      }
      return urls;
    } finally {
      this.polling = false;
    }
  }

  reset(): void {
    this.wasEnabled = false;
    this.lastSeenRaw = null;
    this.seenUrls.clear();
  }
}

/** Background React hook polling system clipboard while `clipboard_monitor_enabled` is true. */
export function useClipboardMonitor(active: boolean): void {
  const monitorRef = useRef<ClipboardUrlMonitor | null>(null);
  const enabled = useSettingsStore(
    (s) => s.settings?.clipboard_monitor_enabled ?? false,
  );

  useEffect(() => {
    if (!active) return;
    if (!monitorRef.current) {
      monitorRef.current = new ClipboardUrlMonitor({
        onOfferUrl: (url) => {
          sendIpcCommand({
            type: 'offer_download',
            browser_download_id: null,
            url,
          });
        },
      });
    }
    const monitor = monitorRef.current;

    if (!enabled) {
      void monitor.pollOnce({
        enabled: false,
        captureExtensions: [],
        excludedDomains: [],
      });
      return;
    }

    const tick = () => {
      const cur = useSettingsStore.getState().settings;
      if (!cur) return;
      void monitor.pollOnce({
        enabled: cur.clipboard_monitor_enabled,
        captureExtensions: cur.capture_extensions,
        excludedDomains: cur.excluded_domains,
      });
    };

    // Immediate tick establishes initial baseline right when enabled.
    tick();
    const timer = window.setInterval(tick, DEFAULT_CLIPBOARD_POLL_MS);
    return () => {
      window.clearInterval(timer);
    };
  }, [active, enabled]);
}
