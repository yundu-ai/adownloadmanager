INSERT OR IGNORE INTO plugins (
  id, name, summary, description, author, runtime, is_official,
  host_patterns_json, capabilities_json, risk_level, owner_user_id,
  latest_version, download_count, status, created_at, updated_at
) VALUES (
  'official.xiaohongshu-capture', 'Xiaohongshu Video Capture', 'Names videos by note author and title and records the note ID.', 'Names videos by note author and title and records the note ID.', 'ADM Contributors', 'js', 1,
  '["xiaohongshu.com","*.xiaohongshu.com","xhslink.com"]', '["capture"]', 'safe', 'user-adm-official', '1.0.0', 0, 'published', '2027-01-02T02:00:00.000Z', '2027-01-02T02:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, manifest_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, changelog, review_status, permissions_json, risk_level, created_at
) VALUES (
  'official.xiaohongshu-capture@1.0.0', 'official.xiaohongshu-capture', '1.0.0',
  '{"schema_version":1,"id":"official.xiaohongshu-capture","name":"Xiaohongshu Video Capture","version":"1.0.0","description":"Names videos by note author and title and records the note ID.","author":"ADM Contributors","runtime":"js","entry":"plugin.js","priority":75,"host_patterns":["xiaohongshu.com","*.xiaohongshu.com","xhslink.com"],"capabilities":["capture"],"capture":{"host_patterns":["xiaohongshu.com","*.xiaohongshu.com","xhslink.com"],"fields":{"note_id":[{"kind":"url_regex","regex":"/(?:explore|red_video|discovery/item)/([a-zA-Z0-9]+)","group":1},{"kind":"global","path":"__INITIAL_STATE__.admNote.id"}],"author":[{"kind":"dom","scope":"document","selectors":[".author-wrapper .name",".author .username",".author .name"]},{"kind":"global","path":"__INITIAL_STATE__.admNote.author"},{"kind":"dom","scope":"document","selectors":["meta[name=\"author\"]"]}],"title":[{"kind":"dom","scope":"document","selectors":["#detail-title",".note-content .title"]},{"kind":"global","path":"__INITIAL_STATE__.admNote.title"},{"kind":"dom","scope":"document","selectors":["meta[property=\"og:title\"]"]}]}}}', NULL,
  'plugins/official.xiaohongshu-capture/1.0.0/package.zip', '0000000000000000000000000000000000000000000000000000000000000000',
  2048, 'Names videos by note author and title and records the note ID.', 'approved', '{}', 'safe', '2027-01-02T02:00:00.000Z'
);

INSERT OR IGNORE INTO plugins (
  id, name, summary, description, author, runtime, is_official,
  host_patterns_json, capabilities_json, risk_level, owner_user_id,
  latest_version, download_count, status, created_at, updated_at
) VALUES (
  'official.telegram-capture', 'Telegram Public Video Capture', 'Names public videos by channel, message ID and post summary.', 'Names public videos by channel, message ID and post summary.', 'ADM Contributors', 'js', 1,
  '["t.me"]', '["capture"]', 'safe', 'user-adm-official', '1.0.0', 0, 'published', '2027-01-02T02:00:00.000Z', '2027-01-02T02:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, manifest_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, changelog, review_status, permissions_json, risk_level, created_at
) VALUES (
  'official.telegram-capture@1.0.0', 'official.telegram-capture', '1.0.0',
  '{"schema_version":1,"id":"official.telegram-capture","name":"Telegram Public Video Capture","version":"1.0.0","description":"Names public videos by channel, message ID and post summary.","author":"ADM Contributors","runtime":"js","entry":"plugin.js","priority":75,"host_patterns":["t.me"],"capabilities":["capture"],"capture":{"host_patterns":["t.me"],"fields":{"post":[{"kind":"dom","scope":"active_media","selectors":["a.tgme_widget_message_date"],"attribute":"href"}],"channel":[{"kind":"dom","scope":"active_media","selectors":[".tgme_widget_message_owner_name"]},{"kind":"dom","scope":"document","selectors":[".tgme_channel_info_header_title"]},{"kind":"url_regex","regex":"t[.]me/(?:s/)?([A-Za-z0-9_]+)","group":1}],"message_id":[{"kind":"url_regex","regex":"t[.]me/(?:s/)?[A-Za-z0-9_]+/([0-9]+)","group":1}],"summary":[{"kind":"dom","scope":"active_media","selectors":[".tgme_widget_message_text"]},{"kind":"dom","scope":"document","selectors":["meta[property=\"og:description\"]"]}]},"active_media_scope":{"container_selectors":[".tgme_widget_message"],"prefer_playing_video":true}}}', NULL,
  'plugins/official.telegram-capture/1.0.0/package.zip', '0000000000000000000000000000000000000000000000000000000000000000',
  2048, 'Names public videos by channel, message ID and post summary.', 'approved', '{}', 'safe', '2027-01-02T02:00:00.000Z'
);
