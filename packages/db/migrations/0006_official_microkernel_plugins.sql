INSERT OR IGNORE INTO plugins (
  id, name, summary, description, author, runtime, is_official,
  host_patterns_json, capabilities_json, risk_level, owner_user_id,
  latest_version, download_count, status, created_at, updated_at
) VALUES (
  'official.ytdlp-executor', 'yt-dlp Media Transfer Executor', 'Matches mainstream video platform URLs and delegates execution to yt-dlp outside adm-daemon.', 'Official transfer executor plugin matching mainstream video platform page URLs and delegating download execution to yt-dlp.', 'ADM Contributors', 'js', 1,
  '["*"]', '["transfer_executor"]', 'review_required', 'user-adm-official', '1.0.0', 0, 'published', '2027-01-02T16:00:00.000Z', '2027-01-02T16:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, manifest_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, changelog, review_status, permissions_json, risk_level, created_at
) VALUES (
  'official.ytdlp-executor@1.0.0', 'official.ytdlp-executor', '1.0.0',
  '{"schema_version":2,"id":"official.ytdlp-executor","name":"yt-dlp Media Transfer Executor","version":"1.0.0","description":"Official transfer executor plugin matching mainstream video platform page URLs and delegating download execution to yt-dlp.","author":"ADM Contributors","license":"MIT","engines":{"adm":">=0.1.0"},"runtime":"js","entry":"plugin.js","priority":10,"host_patterns":["*"],"capabilities":["transfer_executor"],"provides":["transfer.executor"],"requires_tools":["yt-dlp"],"permissions":{"process":{"programs":["yt-dlp"]}}}', NULL,
  'plugins/official.ytdlp-executor/1.0.0/package.zip', '0000000000000000000000000000000000000000000000000000000000000000',
  4096, 'Decoupled official yt-dlp transfer executor plugin.', 'approved', '{"process":{"programs":["yt-dlp"]}}', 'review_required', '2027-01-02T16:00:00.000Z'
);

INSERT OR IGNORE INTO plugins (
  id, name, summary, description, author, runtime, is_official,
  host_patterns_json, capabilities_json, risk_level, owner_user_id,
  latest_version, download_count, status, created_at, updated_at
) VALUES (
  'official.subtitle-providers', 'Multi-Platform Subtitle Providers', 'Routes platform-specific subtitle extraction (bilibili-cli / yt-dlp) via subtitle.provider extension point.', 'Official subtitle provider plugin routing platform-specific subtitle extraction (bilibili-cli / yt-dlp).', 'ADM Contributors', 'js', 1,
  '["*"]', '["subtitle_provider"]', 'review_required', 'user-adm-official', '1.0.0', 0, 'published', '2027-01-02T16:00:00.000Z', '2027-01-02T16:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, manifest_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, changelog, review_status, permissions_json, risk_level, created_at
) VALUES (
  'official.subtitle-providers@1.0.0', 'official.subtitle-providers', '1.0.0',
  '{"schema_version":2,"id":"official.subtitle-providers","name":"Multi-Platform Subtitle Providers","version":"1.0.0","description":"Official subtitle provider plugin routing platform-specific subtitle extraction (bilibili-cli / yt-dlp).","author":"ADM Contributors","license":"MIT","engines":{"adm":">=0.1.0"},"runtime":"js","entry":"plugin.js","priority":10,"host_patterns":["*"],"capabilities":["subtitle_provider"],"provides":["subtitle.provider"],"requires_tools":["yt-dlp","bilibili-cli"],"permissions":{"process":{"programs":["yt-dlp","bilibili-cli"]}}}', NULL,
  'plugins/official.subtitle-providers/1.0.0/package.zip', '0000000000000000000000000000000000000000000000000000000000000000',
  2048, 'Decoupled official subtitle providers plugin.', 'approved', '{"process":{"programs":["yt-dlp","bilibili-cli"]}}', 'review_required', '2027-01-02T16:00:00.000Z'
);
