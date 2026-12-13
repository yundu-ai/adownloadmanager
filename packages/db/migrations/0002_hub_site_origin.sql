-- Point seeded rows at the current hub origin.
-- The origin lives in packages/plugin-contract/src/site.ts; rows below store
-- absolute URLs, so a future domain move needs a follow-up migration like this.

UPDATE plugins
SET homepage = replace(homepage, 'https://adm.dev', 'https://adownloadmanager.yunduapi.dev')
WHERE homepage LIKE 'https://adm.dev/%';

UPDATE plugin_versions
SET manifest_json = replace(manifest_json, 'https://adm.dev', 'https://adownloadmanager.yunduapi.dev')
WHERE manifest_json LIKE '%https://adm.dev/%';
