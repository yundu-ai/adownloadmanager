-- Official social media capture plugins: Instagram, X/Twitter, and Facebook.
INSERT OR IGNORE INTO plugins (
  id, name, summary, description, author, runtime, is_official,
  host_patterns_json, capabilities_json, risk_level, owner_user_id,
  latest_version, download_count, status, created_at, updated_at
) VALUES
(
  'official.instagram-capture',
  'Instagram Reels & Posts Capture',
  'Extracts Instagram author handles, captions, and reel/post IDs for clean video naming.',
  'Official ADM plugin for Instagram Reels, Posts, TV, and Stories. Extracts author handles, captions, and post IDs for clean MP4 filenames.',
  'ADM Contributors',
  'js',
  1,
  '["instagram.com","*.instagram.com"]',
  '["capture"]',
  'safe', 'user-adm-official',
  '1.0.0',
  0,
  'published',
  '2027-01-02T02:00:00.000Z',
  '2027-01-02T02:00:00.000Z'
),
(
  'official.x-twitter-capture',
  'X / Twitter Video Capture',
  'Extracts X / Twitter handles, post text, and status IDs for clean video filenames.',
  'Official ADM plugin for X and Twitter status videos and broadcasts. Formats filenames using @handle and post text.',
  'ADM Contributors',
  'js',
  1,
  '["x.com","*.x.com","twitter.com","*.twitter.com"]',
  '["capture"]',
  'safe', 'user-adm-official',
  '1.0.0',
  0,
  'published',
  '2027-01-02T02:00:00.000Z',
  '2027-01-02T02:00:00.000Z'
),
(
  'official.facebook-capture',
  'Facebook Reels & Watch Capture',
  'Extracts Facebook Watch and Reel titles, creators, and video IDs for clean filenames.',
  'Official ADM plugin for Facebook Watch, Reels, and fb.watch short links. Strips site suffixes and produces clean MP4 filenames.',
  'ADM Contributors',
  'js',
  1,
  '["facebook.com","*.facebook.com","fb.watch"]',
  '["capture"]',
  'safe', 'user-adm-official',
  '1.0.0',
  0,
  'published',
  '2027-01-02T02:00:00.000Z',
  '2027-01-02T02:00:00.000Z'
);

INSERT OR IGNORE INTO plugin_versions (
  id, plugin_id, version, manifest_json, settings_schema_json,
  r2_key, sha256, archive_size_bytes, changelog,
  review_status, permissions_json, risk_level, created_at
) VALUES
(
  'official.instagram-capture@1.0.0',
  'official.instagram-capture',
  '1.0.0',
  '{"schema_version":1,"id":"official.instagram-capture","name":"Instagram Reels & Posts Capture","version":"1.0.0","runtime":"js","entry":"plugin.js","priority":75,"host_patterns":["instagram.com","*.instagram.com"],"capabilities":["capture"]}',
  NULL,
  'plugins/official.instagram-capture/1.0.0/package.zip',
  '0000000000000000000000000000000000000000000000000000000000000000',
  2048,
  'Initial official Instagram Reels & Posts capture plugin.',
  'approved', '{}', 'safe',
  '2027-01-02T02:00:00.000Z'
),
(
  'official.x-twitter-capture@1.0.0',
  'official.x-twitter-capture',
  '1.0.0',
  '{"schema_version":1,"id":"official.x-twitter-capture","name":"X / Twitter Video Capture","version":"1.0.0","runtime":"js","entry":"plugin.js","priority":75,"host_patterns":["x.com","*.x.com","twitter.com","*.twitter.com"],"capabilities":["capture"]}',
  NULL,
  'plugins/official.x-twitter-capture/1.0.0/package.zip',
  '0000000000000000000000000000000000000000000000000000000000000000',
  2048,
  'Initial official X / Twitter video capture plugin.',
  'approved', '{}', 'safe',
  '2027-01-02T02:00:00.000Z'
),
(
  'official.facebook-capture@1.0.0',
  'official.facebook-capture',
  '1.0.0',
  '{"schema_version":1,"id":"official.facebook-capture","name":"Facebook Reels & Watch Capture","version":"1.0.0","runtime":"js","entry":"plugin.js","priority":75,"host_patterns":["facebook.com","*.facebook.com","fb.watch"],"capabilities":["capture"]}',
  NULL,
  'plugins/official.facebook-capture/1.0.0/package.zip',
  '0000000000000000000000000000000000000000000000000000000000000000',
  2048,
  'Initial official Facebook Reels & Watch capture plugin.',
  'approved', '{}', 'safe',
  '2027-01-02T02:00:00.000Z'
);
