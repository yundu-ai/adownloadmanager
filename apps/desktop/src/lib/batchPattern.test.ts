import { describe, expect, it } from 'vitest';
import {
  DEFAULT_MAX_BATCH_ITEMS,
  expandBatchPattern,
  parseEf2,
  parseImportFile,
  parseTxtUrls,
  serializeEf2,
  serializeTxtUrls,
} from './batchPattern';

describe('batchPattern: wildcard expansion & .txt/.ef2 import/export', () => {
  it('expands numeric ranges preserving leading-zero width and step', () => {
    expect(expandBatchPattern('https://cdn.example.com/file_[001-005:2].zip')).toEqual([
      'https://cdn.example.com/file_001.zip',
      'https://cdn.example.com/file_003.zip',
      'https://cdn.example.com/file_005.zip',
    ]);

    expect(expandBatchPattern('https://cdn.example.com/p[8-11].png')).toEqual([
      'https://cdn.example.com/p8.png',
      'https://cdn.example.com/p9.png',
      'https://cdn.example.com/p10.png',
      'https://cdn.example.com/p11.png',
    ]);
  });

  it('expands single-case ASCII letter ranges with optional step', () => {
    expect(expandBatchPattern('https://cdn.example.com/vol-[a-c].pdf')).toEqual([
      'https://cdn.example.com/vol-a.pdf',
      'https://cdn.example.com/vol-b.pdf',
      'https://cdn.example.com/vol-c.pdf',
    ]);

    expect(expandBatchPattern('https://cdn.example.com/part-[A-E:2].bin')).toEqual([
      'https://cdn.example.com/part-A.bin',
      'https://cdn.example.com/part-C.bin',
      'https://cdn.example.com/part-E.bin',
    ]);
  });

  it('computes multi-group Cartesian products and returns literal URLs untouched', () => {
    expect(
      expandBatchPattern('https://img.example.com/s[01-02]/pic_[a-b].jpg'),
    ).toEqual([
      'https://img.example.com/s01/pic_a.jpg',
      'https://img.example.com/s01/pic_b.jpg',
      'https://img.example.com/s02/pic_a.jpg',
      'https://img.example.com/s02/pic_b.jpg',
    ]);

    expect(expandBatchPattern('  https://example.com/single.iso  ')).toEqual([
      'https://example.com/single.iso',
    ]);
  });

  it('rejects malformed ranges, reversed bounds, invalid steps, and oversized Cartesian expansions', () => {
    expect(() => expandBatchPattern('   ')).toThrow(/empty/i);
    expect(() => expandBatchPattern('https://example.com/[01-05')).toThrow(/unclosed/i);
    expect(() => expandBatchPattern('https://example.com/01-05].jpg')).toThrow(/unexpected '\]'/i);
    expect(() => expandBatchPattern('https://example.com/[].jpg')).toThrow(/empty range/i);
    expect(() => expandBatchPattern('https://example.com/[10-05].jpg')).toThrow(/reversed/i);
    expect(() => expandBatchPattern('https://example.com/[z-a].jpg')).toThrow(/reversed/i);
    expect(() => expandBatchPattern('https://example.com/[a-Z].jpg')).toThrow(/invalid range/i);
    expect(() => expandBatchPattern('https://example.com/[1-5:0].jpg')).toThrow(/invalid step/i);
    expect(() =>
      expandBatchPattern('https://example.com/[001-200]/[001-100].jpg', DEFAULT_MAX_BATCH_ITEMS),
    ).toThrow(/exceeds maximum limit/i);
    expect(() =>
      expandBatchPattern('https://example.com/[1-10].jpg', 5),
    ).toThrow(/exceeding limit 5/i);
  });

  it('parses and serializes .txt URL lists while ignoring comments and invalid lines', () => {
    const raw = [
      '# release mirrors',
      '',
      '  https://a.example.com/one.zip  ',
      'not a url',
      'ftp://files.example.com/two.tar.gz',
      'HTTP://b.example.com/three.iso',
    ].join('\n');

    const entries = parseTxtUrls(raw);
    expect(entries).toHaveLength(3);
    expect(entries.map((e) => e.url)).toEqual([
      'https://a.example.com/one.zip',
      'ftp://files.example.com/two.tar.gz',
      'HTTP://b.example.com/three.iso',
    ]);

    expect(serializeTxtUrls(entries)).toBe(
      'https://a.example.com/one.zip\nftp://files.example.com/two.tar.gz\nHTTP://b.example.com/three.iso\n',
    );
  });

  it('parses and round-trips full IDM .ef2 blocks preserving all metadata fields', () => {
    const ef2 = [
      '<',
      'https://dl.example.com/protected/archive.7z',
      'filename: custom-archive.7z',
      'referer: https://dl.example.com/releases',
      'cookie: sid=xyz; theme=dark',
      'User-Agent: ADM-Test/2.0',
      'username: alice',
      'password: s3cr3t',
      'description: Nightly build',
      'X-Custom: keep-me',
      '>',
      '<',
      'https://dl.example.com/public.pdf',
      '>',
    ].join('\n');

    const parsed = parseEf2(ef2);
    expect(parsed).toHaveLength(2);
    expect(parsed[0]).toEqual({
      url: 'https://dl.example.com/protected/archive.7z',
      filename: 'custom-archive.7z',
      referer: 'https://dl.example.com/releases',
      cookies: 'sid=xyz; theme=dark',
      user_agent: 'ADM-Test/2.0',
      username: 'alice',
      password: 's3cr3t',
      description: 'Nightly build',
      headers: { 'X-Custom': 'keep-me' },
    });
    expect(parsed[1].url).toBe('https://dl.example.com/public.pdf');

    const serialized = serializeEf2(parsed);
    const reparsed = parseImportFile(serialized, 'backup.ef2');
    expect(reparsed).toHaveLength(2);
    expect(reparsed[0].filename).toBe('custom-archive.7z');
    expect(reparsed[0].username).toBe('alice');
    expect(reparsed[0].password).toBe('s3cr3t');
    expect(reparsed[0].cookies).toBe('sid=xyz; theme=dark');
    expect(reparsed[0].referer).toBe('https://dl.example.com/releases');
    expect(reparsed[0].description).toBe('Nightly build');
  });

  it('rejects malformed .ef2 blocks and auto-detects .ef2 vs .txt imports', () => {
    expect(() => parseEf2('<\n<\nhttps://a.test/1\n>')).toThrow(/nested '<'/i);
    expect(() => parseEf2('>\nhttps://a.test/1')).toThrow(/unexpected '>'/i);
    expect(() => parseEf2('<\nhttps://a.test/1')).toThrow(/unterminated '<'/i);

    const autoEf2 = parseImportFile('<\nhttps://a.test/item.bin\nfilename: item.bin\n>');
    expect(autoEf2).toHaveLength(1);
    expect(autoEf2[0].filename).toBe('item.bin');

    const autoTxt = parseImportFile('https://a.test/1.zip\nhttps://a.test/2.zip', 'urls.txt');
    expect(autoTxt).toHaveLength(2);
  });
});
