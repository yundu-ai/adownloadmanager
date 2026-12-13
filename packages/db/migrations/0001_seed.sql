-- Seed initial ADM Plugin Hub records (idempotent)

INSERT OR IGNORE INTO users (
  id, github_id, login, name, avatar_url, email, role, created_at, updated_at
) VALUES (
  'user-adm-official',
  '0',
  'adm-official',
  'ADM Contributors',
  'https://avatars.githubusercontent.com/u/0?v=4',
  NULL,
  'admin',
  '2026-12-01T00:00:00.000Z',
  '2026-12-01T00:00:00.000Z'
);

-- 1. Built-in Douyin Smart Naming (mirrors /plugins/builtin/douyin/manifest.json)
INSERT OR IGNORE INTO plugins (
  id, owner_user_id, name, summary, description, author, homepage, repository_url,
  runtime, capabilities_json, host_patterns_json, latest_version, risk_level,
  status, is_official, download_count, created_at, updated_at
) VALUES (
  'builtin.douyin',
  'user-adm-official',
  'Douyin Smart Naming',
  'Extracts active Douyin video author, caption, and video ID for clean customizable filenames.',
  'Built-in TS sandbox plugin combining MV3 declarative Capture Rules (active_media_scope, modal fallbacks, RENDER_DATA & feed JSON extraction) with oxc + boa_engine filename normalization while preserving actual media extensions.',
  'ADM Contributors',
  'https://adm.dev/plugins/builtin.douyin',
  'https://github.com/adm-project/adownloadmanager/tree/main/plugins/builtin/douyin',
  'ts',
  '["capture"]',
  '["douyin.com","*.douyin.com","iesdouyin.com","*.iesdouyin.com"]',
  '1.1.0',
  'safe',
  'published',
  1,
  1840,
  '2026-12-01T08:00:00.000Z',
  '2026-12-12T10:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, changelog, manifest_json, permissions_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, risk_level, review_status, review_notes,
  reviewed_by_user_id, download_count, created_at
) VALUES (
  'ver-builtin-douyin-1-1-0',
  'builtin.douyin',
  '1.1.0',
  'Added RENDER_DATA fallback, strip_hashtags toggle, and active swiper container scoping.',
  '{"$schema":"https://adm.dev/schemas/plugin/manifest.schema.json","schema_version":1,"id":"builtin.douyin","name":"Douyin Smart Naming","version":"1.1.0","description":"Extracts the active Douyin video''s author, caption, and video ID to generate clean customizable filenames preserving the actual media format instead of HTML head title.","author":"ADM Contributors","runtime":"ts","entry":"plugin.ts","priority":100,"host_patterns":["douyin.com","*.douyin.com","iesdouyin.com","*.iesdouyin.com"],"capabilities":["capture"],"settings_schema":{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","additionalProperties":false,"properties":{"filename_template":{"type":"string","title":"Filename Template","description":"Supported placeholders: {author}, {description}, {video_id}.","default":"{author} - {description}","minLength":1,"maxLength":120},"strip_hashtags":{"type":"boolean","title":"Strip #hashtags","description":"Remove #topic tags from the video caption when generating filenames.","default":false},"strip_at_prefix":{"type":"boolean","title":"Strip leading @ from author","description":"Remove leading ''@'' prefix from author nicknames.","default":true},"append_video_id":{"type":"boolean","title":"Append video ID suffix","description":"Append [video_id] when a video ID is available and not already in the template.","default":false},"max_filename_length":{"type":"integer","title":"Max filename length","description":"Maximum character length of the generated stem before extension.","default":120,"minimum":24,"maximum":200}}}}',
  '{}',
  '{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","additionalProperties":false,"properties":{"filename_template":{"type":"string","title":"Filename Template","description":"Supported placeholders: {author}, {description}, {video_id}.","default":"{author} - {description}","minLength":1,"maxLength":120},"strip_hashtags":{"type":"boolean","title":"Strip #hashtags","description":"Remove #topic tags from the video caption when generating filenames.","default":false},"strip_at_prefix":{"type":"boolean","title":"Strip leading @ from author","description":"Remove leading ''@'' prefix from author nicknames.","default":true},"append_video_id":{"type":"boolean","title":"Append video ID suffix","description":"Append [video_id] when a video ID is available and not already in the template.","default":false},"max_filename_length":{"type":"integer","title":"Max filename length","description":"Maximum character length of the generated stem before extension.","default":120,"minimum":24,"maximum":200}}}',
  'plugins/builtin.douyin/1.1.0/builtin.douyin-1.1.0.zip',
  '0000000000000000000000000000000000000000000000000000000000000000',
  4096,
  'safe',
  'approved',
  'First-party built-in plugin synced from repository.',
  'user-adm-official',
  1840,
  '2026-12-12T10:00:00.000Z'
);

-- 2. Pure declarative Capture Rule example: Bilibili Title & UP Enrichment
INSERT OR IGNORE INTO plugins (
  id, owner_user_id, name, summary, description, author, homepage, repository_url,
  runtime, capabilities_json, host_patterns_json, latest_version, risk_level,
  status, is_official, download_count, created_at, updated_at
) VALUES (
  'official.bilibili-capture',
  'user-adm-official',
  'Bilibili Declarative Capture',
  'Zero-script MV3 declarative Capture Rule for Bilibili BV IDs, UP nicknames, and multipart titles.',
  'Pure declarative JSON Capture Rule with zero executable code and zero sensitive permissions. Runs directly inside the 5-browser MV3 extension for instant title, UP name, and BV identifier enrichment.',
  'ADM Contributors',
  'https://adm.dev/plugins/official.bilibili-capture',
  'https://github.com/adm-project/adownloadmanager',
  'declarative',
  '["capture"]',
  '["bilibili.com","*.bilibili.com","b23.tv"]',
  '1.0.2',
  'safe',
  'published',
  1,
  960,
  '2026-12-03T12:00:00.000Z',
  '2026-12-11T09:30:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, changelog, manifest_json, permissions_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, risk_level, review_status, review_notes,
  reviewed_by_user_id, download_count, created_at
) VALUES (
  'ver-official-bilibili-1-0-2',
  'official.bilibili-capture',
  '1.0.2',
  'Added multi-part episode selector and b23.tv short link domain match.',
  '{"$schema":"https://adm.dev/schemas/plugin/manifest.schema.json","schema_version":1,"id":"official.bilibili-capture","name":"Bilibili Declarative Capture","version":"1.0.2","description":"Zero-script MV3 declarative Capture Rule for Bilibili BV IDs, UP nicknames, and multipart titles.","author":"ADM Contributors","runtime":"declarative","priority":80,"host_patterns":["bilibili.com","*.bilibili.com","b23.tv"],"capabilities":["capture"],"capture":{"host_patterns":["bilibili.com","*.bilibili.com"],"fields":{"video_id":[{"kind":"url_regex","regex":"/(BV[0-9A-Za-z]+)","group":1}],"author":[{"kind":"dom","scope":"document","selectors":[".up-name",".up-info-container .name"]}],"title":[{"kind":"dom","scope":"document","selectors":["h1.video-title","h1"]}]}}}',
  '{}',
  NULL,
  'plugins/official.bilibili-capture/1.0.2/official.bilibili-capture-1.0.2.zip',
  '0000000000000000000000000000000000000000000000000000000000000000',
  2048,
  'safe',
  'approved',
  'Auto-approved: pure declarative rule with zero sensitive permissions.',
  'user-adm-official',
  960,
  '2026-12-11T09:30:00.000Z'
);

-- 3. JS sandbox plugin declaring scoped network permission (demonstrates transparent review)
INSERT OR IGNORE INTO plugins (
  id, owner_user_id, name, summary, description, author, homepage, repository_url,
  runtime, capabilities_json, host_patterns_json, latest_version, risk_level,
  status, is_official, download_count, created_at, updated_at
) VALUES (
  'official.youtube-chapters',
  'user-adm-official',
  'YouTube Metadata & Chapter Resolver',
  'Resolves canonical video titles, channel handles, and chapter metadata for YouTube downloads.',
  'Sandboxed JS plugin running inside adm-daemon boa_engine. Requests strictly scoped read-only network access to www.youtube.com to resolve canonical metadata and chapter markers while honoring ADM''s no-DRM-bypass boundary.',
  'ADM Contributors',
  'https://adm.dev/plugins/official.youtube-chapters',
  'https://github.com/adm-project/adownloadmanager',
  'js',
  '["capture","resolve_url"]',
  '["youtube.com","*.youtube.com","youtu.be"]',
  '0.9.0',
  'review_required',
  'published',
  1,
  620,
  '2026-12-05T15:00:00.000Z',
  '2026-12-12T18:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, changelog, manifest_json, permissions_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, risk_level, review_status, review_notes,
  reviewed_by_user_id, download_count, created_at
) VALUES (
  'ver-official-youtube-0-9-0',
  'official.youtube-chapters',
  '0.9.0',
  'Initial release with scoped www.youtube.com metadata resolver and chapter filename presets.',
  '{"$schema":"https://adm.dev/schemas/plugin/manifest.schema.json","schema_version":1,"id":"official.youtube-chapters","name":"YouTube Metadata & Chapter Resolver","version":"0.9.0","description":"Resolves canonical video titles, channel handles, and chapter metadata for YouTube downloads.","author":"ADM Contributors","runtime":"js","entry":"plugin.js","priority":70,"host_patterns":["youtube.com","*.youtube.com","youtu.be"],"capabilities":["capture","resolve_url"],"permissions":{"network":{"domains":["www.youtube.com"]}},"settings_schema":{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","additionalProperties":false,"properties":{"include_channel":{"type":"boolean","title":"Include channel handle","description":"Prefix filenames with channel name.","default":true},"prefer_iso_date":{"type":"boolean","title":"Prefix upload date","description":"Add YYYY-MM-DD publish date prefix.","default":false}}}}',
  '{"network":{"domains":["www.youtube.com"]}}',
  '{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","additionalProperties":false,"properties":{"include_channel":{"type":"boolean","title":"Include channel handle","description":"Prefix filenames with channel name.","default":true},"prefer_iso_date":{"type":"boolean","title":"Prefix upload date","description":"Add YYYY-MM-DD publish date prefix.","default":false}}}',
  'plugins/official.youtube-chapters/0.9.0/official.youtube-chapters-0.9.0.zip',
  '0000000000000000000000000000000000000000000000000000000000000000',
  3584,
  'review_required',
  'approved',
  'Reviewed: network permission scoped strictly to www.youtube.com.',
  'user-adm-official',
  620,
  '2026-12-12T18:00:00.000Z'
);

-- 4. Wasm Component Model (WIT) plugin declaring fs + process permissions
INSERT OR IGNORE INTO plugins (
  id, owner_user_id, name, summary, description, author, homepage, repository_url,
  runtime, capabilities_json, host_patterns_json, latest_version, risk_level,
  status, is_official, download_count, created_at, updated_at
) VALUES (
  'official.wasm-media-tagger',
  'user-adm-official',
  'Wasm Faststart & Metadata Tagger',
  'WebAssembly Component Model (WIT) post-download hook that injects clean MP4 tags and faststart atoms.',
  'Compiled Rust WebAssembly Component executing inside adm-daemon''s fuel-metered wasmtime sandbox. Uses explicit download_artifacts filesystem permission and whitelisted ffmpeg binary approval for lossless metadata tagging.',
  'ADM Contributors',
  'https://adm.dev/plugins/official.wasm-media-tagger',
  'https://github.com/adm-project/adownloadmanager/tree/main/examples/wasm-plugin-example',
  'wasm',
  '["download_hooks"]',
  '["*"]',
  '0.4.2',
  'review_required',
  'published',
  1,
  415,
  '2026-12-06T10:00:00.000Z',
  '2026-12-13T01:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, changelog, manifest_json, permissions_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, risk_level, review_status, review_notes,
  reviewed_by_user_id, download_count, created_at
) VALUES (
  'ver-official-wasm-tagger-0-4-2',
  'official.wasm-media-tagger',
  '0.4.2',
  'Upgraded to wasmtime Component Model WIT contract v1 with configurable faststart behavior.',
  '{"$schema":"https://adm.dev/schemas/plugin/manifest.schema.json","schema_version":1,"id":"official.wasm-media-tagger","name":"Wasm Faststart & Metadata Tagger","version":"0.4.2","description":"WebAssembly Component Model (WIT) post-download hook that injects clean MP4 tags and faststart atoms.","author":"ADM Contributors","runtime":"wasm","entry":"plugin.wasm","priority":20,"host_patterns":["*"],"capabilities":["download_hooks"],"permissions":{"fs":{"download_artifacts":true},"process":{"programs":["ffmpeg"]}},"settings_schema":{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","additionalProperties":false,"properties":{"enable_faststart":{"type":"boolean","title":"Enable MP4 +faststart","description":"Move moov atom to the front for instant web playback.","default":true},"write_source_comment":{"type":"boolean","title":"Embed source URL comment","description":"Store the originating page URL inside container metadata.","default":false}}}}',
  '{"fs":{"download_artifacts":true},"process":{"programs":["ffmpeg"]}}',
  '{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","additionalProperties":false,"properties":{"enable_faststart":{"type":"boolean","title":"Enable MP4 +faststart","description":"Move moov atom to the front for instant web playback.","default":true},"write_source_comment":{"type":"boolean","title":"Embed source URL comment","description":"Store the originating page URL inside container metadata.","default":false}}}',
  'plugins/official.wasm-media-tagger/0.4.2/official.wasm-media-tagger-0.4.2.zip',
  '0000000000000000000000000000000000000000000000000000000000000000',
  18432,
  'review_required',
  'approved',
  'Reviewed: audited WIT component binary, scoped strictly to download_artifacts and ffmpeg.',
  'user-adm-official',
  415,
  '2026-12-13T01:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_audit_logs (
  id, plugin_id, version, actor_user_id, action, detail, created_at
) VALUES
  ('audit-douyin-1-1-0', 'builtin.douyin', '1.1.0', 'user-adm-official', 'published_auto', 'Synced official built-in plugin manifest.', '2026-12-12T10:00:00.000Z'),
  ('audit-bilibili-1-0-2', 'official.bilibili-capture', '1.0.2', 'user-adm-official', 'published_auto', 'Auto-approved declarative capture rule.', '2026-12-11T09:30:00.000Z'),
  ('audit-youtube-0-9-0', 'official.youtube-chapters', '0.9.0', 'user-adm-official', 'review_approved', 'Verified scoped network permission for www.youtube.com.', '2026-12-12T18:00:00.000Z'),
  ('audit-wasm-0-4-2', 'official.wasm-media-tagger', '0.4.2', 'user-adm-official', 'review_approved', 'Verified WIT fuel sandbox & download_artifacts scope.', '2026-12-13T01:00:00.000Z');
