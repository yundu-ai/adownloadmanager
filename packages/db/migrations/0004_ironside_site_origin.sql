-- 1. Store plugin .zip archives directly in D1 chunks (384 KiB raw / 512 KiB base64 per row,
--    well within D1's 1 MiB statement limit) so the hub runs on D1-only accounts and can
--    optionally layer an R2 bucket in front later without migrating existing packages.
CREATE TABLE IF NOT EXISTS plugin_archive_chunks (
  archive_key TEXT NOT NULL,
  chunk_index INTEGER NOT NULL,
  chunk_count INTEGER NOT NULL,
  chunk_base64 TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  total_bytes INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (archive_key, chunk_index)
);

CREATE INDEX IF NOT EXISTS plugin_archive_chunks_key_idx
  ON plugin_archive_chunks (archive_key);

-- 2. Point seeded and existing rows at the new hub origin (adownloadmanager.ironside.rs).
--    The canonical origin lives in packages/plugin-contract/src/site.ts (SITE_ORIGIN).
UPDATE plugins
SET homepage = replace(homepage, 'https://adownloadmanager.yunduapi.dev', 'https://adownloadmanager.ironside.rs')
WHERE homepage LIKE 'https://adownloadmanager.yunduapi.dev/%';

UPDATE plugin_versions
SET manifest_json = replace(manifest_json, 'https://adownloadmanager.yunduapi.dev', 'https://adownloadmanager.ironside.rs')
WHERE manifest_json LIKE '%https://adownloadmanager.yunduapi.dev/%';
