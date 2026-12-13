-- ADM Plugin Hub D1 initial schema (aligned with packages/db/src/schema.ts)

CREATE TABLE IF NOT EXISTS users (
  id TEXT PRIMARY KEY NOT NULL,
  github_id TEXT NOT NULL,
  login TEXT NOT NULL,
  name TEXT NOT NULL,
  avatar_url TEXT NOT NULL,
  email TEXT,
  role TEXT NOT NULL DEFAULT 'developer',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS users_github_id_idx ON users (github_id);
CREATE UNIQUE INDEX IF NOT EXISTS users_login_idx ON users (login);

CREATE TABLE IF NOT EXISTS sessions (
  token_hash TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  expires_at TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS sessions_user_id_idx ON sessions (user_id);

CREATE TABLE IF NOT EXISTS oauth_states (
  state TEXT PRIMARY KEY NOT NULL,
  return_to TEXT NOT NULL DEFAULT '/submit',
  expires_at TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS plugins (
  id TEXT PRIMARY KEY NOT NULL,
  owner_user_id TEXT REFERENCES users (id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  summary TEXT NOT NULL,
  description TEXT NOT NULL,
  author TEXT NOT NULL,
  homepage TEXT,
  repository_url TEXT,
  runtime TEXT NOT NULL,
  capabilities_json TEXT NOT NULL,
  host_patterns_json TEXT NOT NULL,
  latest_version TEXT NOT NULL,
  risk_level TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'published',
  is_official INTEGER NOT NULL DEFAULT 0,
  download_count INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS plugins_status_idx ON plugins (status);
CREATE INDEX IF NOT EXISTS plugins_runtime_idx ON plugins (runtime);
CREATE INDEX IF NOT EXISTS plugins_risk_level_idx ON plugins (risk_level);
CREATE INDEX IF NOT EXISTS plugins_owner_idx ON plugins (owner_user_id);

CREATE TABLE IF NOT EXISTS plugin_versions (
  id TEXT PRIMARY KEY NOT NULL,
  plugin_id TEXT NOT NULL REFERENCES plugins (id) ON DELETE CASCADE,
  version TEXT NOT NULL,
  changelog TEXT NOT NULL DEFAULT '',
  manifest_json TEXT NOT NULL,
  permissions_json TEXT NOT NULL,
  settings_schema_json TEXT,
  r2_key TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  archive_size_bytes INTEGER NOT NULL,
  risk_level TEXT NOT NULL,
  review_status TEXT NOT NULL,
  review_notes TEXT,
  reviewed_by_user_id TEXT REFERENCES users (id) ON DELETE SET NULL,
  download_count INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS plugin_versions_plugin_version_idx
  ON plugin_versions (plugin_id, version);
CREATE INDEX IF NOT EXISTS plugin_versions_review_status_idx
  ON plugin_versions (review_status);

CREATE TABLE IF NOT EXISTS plugin_audit_logs (
  id TEXT PRIMARY KEY NOT NULL,
  plugin_id TEXT NOT NULL REFERENCES plugins (id) ON DELETE CASCADE,
  version TEXT NOT NULL,
  actor_user_id TEXT REFERENCES users (id) ON DELETE SET NULL,
  action TEXT NOT NULL,
  detail TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS plugin_audit_logs_plugin_idx ON plugin_audit_logs (plugin_id);
