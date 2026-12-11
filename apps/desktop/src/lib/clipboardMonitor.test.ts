import { describe, expect, it, vi } from 'vitest';
import {
  ClipboardUrlMonitor,
  extractUrlExtension,
  isExcludedUrl,
  matchesUrlWildcard,
} from '@/lib/clipboardMonitor';
import {
  extractUrlsFromDataTransfer,
  extractUrlsFromLinkFileContent,
  parseHtmlAnchorUrls,
  parseMacWeblocFile,
  parseUriList,
  parseWindowsUrlFile,
} from '@/lib/linkExtract';

describe('ClipboardUrlMonitor: baseline suppression, extension & wildcard filtering, and bounded dedup', () => {
  it('establishes initial baseline on enable and never fires on pre-existing clipboard contents', async () => {
    let clipboardText = 'https://cdn.example.com/preexisting.zip';
    const onOfferUrl = vi.fn();
    const monitor = new ClipboardUrlMonitor({
      readClipboard: async () => clipboardText,
      onOfferUrl,
    });

    const config = {
      enabled: true,
      captureExtensions: ['zip', 'mp4', 'exe'],
      excludedDomains: [],
    };

    // First poll after enabling seeds baseline -> must NOT fire.
    await monitor.pollOnce(config);
    expect(onOfferUrl).not.toHaveBeenCalled();

    // Same clipboard on second poll -> still must NOT fire.
    await monitor.pollOnce(config);
    expect(onOfferUrl).not.toHaveBeenCalled();

    // New URL copied -> fires offer_download once.
    clipboardText = 'https://cdn.example.com/fresh-build.zip';
    await monitor.pollOnce(config);
    expect(onOfferUrl).toHaveBeenCalledTimes(1);
    expect(onOfferUrl).toHaveBeenCalledWith('https://cdn.example.com/fresh-build.zip');

    // Disabling then re-enabling resets baseline so whatever is currently copied does not fire.
    await monitor.pollOnce({ ...config, enabled: false });
    clipboardText = 'https://cdn.example.com/copied-while-disabled.zip';
    await monitor.pollOnce(config);
    expect(onOfferUrl).toHaveBeenCalledTimes(1);

    // Subsequent copy after re-enabling fires again.
    clipboardText = 'https://cdn.example.com/after-reenable.mp4';
    await monitor.pollOnce(config);
    expect(onOfferUrl).toHaveBeenCalledTimes(2);
    expect(onOfferUrl).toHaveBeenLastCalledWith('https://cdn.example.com/after-reenable.mp4');
  });

  it('filters by capture_extensions (http/https/ftp) and URL path wildcard excluded_domains', async () => {
    expect(extractUrlExtension('https://dl.example.com/files/App.ZIP?token=1')).toBe('zip');
    expect(extractUrlExtension('ftp://mirror.example.org/pub/linux.iso')).toBe('iso');
    expect(extractUrlExtension('mailto:user@example.com')).toBeNull();

    // Exact domain, subdomain wildcard, scheme+path, host+path, path-only, any-host path, '?' wildcard
    expect(matchesUrlWildcard('https://ads.example.com/a.zip', 'ads.example.com')).toBe(true);
    expect(matchesUrlWildcard('https://sub.corp.local/a.zip', '*.corp.local')).toBe(true);
    expect(matchesUrlWildcard('https://corp.local/a.zip', '*.corp.local')).toBe(false);
    expect(
      matchesUrlWildcard(
        'https://cdn.example.com/private/nightly/build.zip',
        'https://cdn.example.com/private/*.zip',
      ),
    ).toBe(true);
    expect(
      matchesUrlWildcard(
        'https://cdn.example.com/public/build.zip',
        'https://cdn.example.com/private/*.zip',
      ),
    ).toBe(false);
    expect(
      matchesUrlWildcard('https://edge.example.com/temp/cache.mp4', '*.example.com/temp/*'),
    ).toBe(true);
    expect(matchesUrlWildcard('https://any.site/secret/doc.pdf', '/secret/*')).toBe(true);
    expect(matchesUrlWildcard('https://video.site/ads/pre.mp4', '*/ads/*.mp4')).toBe(true);
    expect(
      matchesUrlWildcard('https://dl.example.com/v2/pkg.zip', 'https://dl.example.com/v?/pkg.zip'),
    ).toBe(true);
    expect(
      isExcludedUrl('https://cdn.example.com/private/a.zip', ['https://cdn.example.com/private/*']),
    ).toBe(true);

    let clipboardText = 'initial text';
    const onOfferUrl = vi.fn();
    const monitor = new ClipboardUrlMonitor({
      readClipboard: async () => clipboardText,
      onOfferUrl,
    });
    const config = {
      enabled: true,
      captureExtensions: ['.zip', 'ISO', 'mp4'],
      excludedDomains: [
        'ads.example.com',
        '*.corp.local',
        'https://cdn.example.com/private/*.zip',
        '*/ads/*.mp4',
      ],
    };

    await monitor.pollOnce(config); // seed baseline

    clipboardText = [
      'https://ads.example.com/skip1.zip',
      'https://files.corp.local/skip2.zip',
      'https://cdn.example.com/private/skip3.zip',
      'https://stream.net/ads/skip4.mp4',
      'https://docs.example.com/page.html',
      'ftp://mirror.example.org/pub/ubuntu.iso',
      'https://cdn.example.com/public/ok.zip?sig=xyz',
    ].join('\n');

    await monitor.pollOnce(config);

    expect(onOfferUrl).toHaveBeenCalledTimes(2);
    expect(onOfferUrl).toHaveBeenNthCalledWith(1, 'ftp://mirror.example.org/pub/ubuntu.iso');
    expect(onOfferUrl).toHaveBeenNthCalledWith(
      2,
      'https://cdn.example.com/public/ok.zip?sig=xyz',
    );
  });

  it('deduplicates captured URLs with a bounded 512-entry FIFO set', async () => {
    let clipboardText = 'baseline';
    const onOfferUrl = vi.fn();
    const monitor = new ClipboardUrlMonitor({
      readClipboard: async () => clipboardText,
      onOfferUrl,
      maxSeenEntries: 512,
    });
    const config = {
      enabled: true,
      captureExtensions: ['zip'],
      excludedDomains: [],
    };

    await monitor.pollOnce(config); // baseline

    clipboardText = 'https://files.example.com/item-0.zip';
    await monitor.pollOnce(config);
    expect(onOfferUrl).toHaveBeenCalledTimes(1);

    // Copy something else, then copy item-0 again -> still deduplicated
    clipboardText = 'plain note';
    await monitor.pollOnce(config);
    clipboardText = 'https://files.example.com/item-0.zip';
    await monitor.pollOnce(config);
    expect(onOfferUrl).toHaveBeenCalledTimes(1);

    // Fill 512 more unique URLs -> item-0 is evicted from the 512-entry ring
    for (let i = 1; i <= 512; i += 1) {
      clipboardText = `https://files.example.com/item-${i}.zip`;
      await monitor.pollOnce(config);
    }
    expect(onOfferUrl).toHaveBeenCalledTimes(513);

    // Most recent URL (item-512) is still deduplicated
    clipboardText = 'reset';
    await monitor.pollOnce(config);
    clipboardText = 'https://files.example.com/item-512.zip';
    await monitor.pollOnce(config);
    expect(onOfferUrl).toHaveBeenCalledTimes(513);

    // Oldest URL (item-0) was evicted so it can now be captured again
    clipboardText = 'https://files.example.com/item-0.zip';
    await monitor.pollOnce(config);
    expect(onOfferUrl).toHaveBeenCalledTimes(514);
  });
});

describe('Link extraction from browser drag data and .url / .webloc / .txt files', () => {
  it('parses text/uri-list, HTML anchors, Windows .url, macOS .webloc, and .txt files', () => {
    expect(
      parseUriList('# comment line\r\nhttps://a.example.com/1.zip\r\nhttps://b.example.com/2.mp4'),
    ).toEqual(['https://a.example.com/1.zip', 'https://b.example.com/2.mp4']);

    expect(
      parseHtmlAnchorUrls(
        '<a href="https://dl.example.com/file.zip?a=1&amp;b=2">Download</a>',
      ),
    ).toEqual(['https://dl.example.com/file.zip?a=1&b=2']);

    expect(
      parseWindowsUrlFile('[InternetShortcut]\r\nURL=https://win.example.com/setup.exe\r\n'),
    ).toEqual(['https://win.example.com/setup.exe']);

    expect(
      parseMacWeblocFile(
        `<?xml version="1.0" encoding="UTF-8"?>
        <plist version="1.0"><dict><key>URL</key><string>https://mac.example.com/app.dmg</string></dict></plist>`,
      ),
    ).toEqual(['https://mac.example.com/app.dmg']);

    expect(
      extractUrlsFromLinkFileContent(
        'links.txt',
        'Download https://one.example.com/a.tar.gz and ftp://two.example.com/b.iso!',
      ),
    ).toEqual(['https://one.example.com/a.tar.gz', 'ftp://two.example.com/b.iso']);

    const fakeDt = {
      getData: (type: string) => {
        if (type === 'text/uri-list') return 'https://drag.example.com/a.zip';
        if (type === 'text/html') return '<a href="https://drag.example.com/a.zip">A</a>';
        return '';
      },
    } as unknown as DataTransfer;
    expect(extractUrlsFromDataTransfer(fakeDt)).toEqual(['https://drag.example.com/a.zip']);
  });
});
