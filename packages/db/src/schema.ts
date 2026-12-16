import { index, integer, primaryKey, sqliteTable, text, uniqueIndex } from "drizzle-orm/sqlite-core"

export const users = sqliteTable(
  "users",
  {
    id: text("id").primaryKey(),
    githubId: text("github_id").notNull(),
    login: text("login").notNull(),
    name: text("name").notNull(),
    avatarUrl: text("avatar_url").notNull(),
    email: text("email"),
    role: text("role", { enum: ["developer", "reviewer", "admin"] })
      .notNull()
      .default("developer"),
    createdAt: text("created_at").notNull(),
    updatedAt: text("updated_at").notNull(),
  },
  (table) => [uniqueIndex("users_github_id_idx").on(table.githubId), uniqueIndex("users_login_idx").on(table.login)],
)

export const sessions = sqliteTable(
  "sessions",
  {
    tokenHash: text("token_hash").primaryKey(),
    userId: text("user_id")
      .notNull()
      .references(() => users.id, { onDelete: "cascade" }),
    expiresAt: text("expires_at").notNull(),
    createdAt: text("created_at").notNull(),
  },
  (table) => [index("sessions_user_id_idx").on(table.userId)],
)

export const oauthStates = sqliteTable("oauth_states", {
  state: text("state").primaryKey(),
  returnTo: text("return_to").notNull().default("/submit"),
  expiresAt: text("expires_at").notNull(),
  createdAt: text("created_at").notNull(),
})

export const plugins = sqliteTable(
  "plugins",
  {
    id: text("id").primaryKey(),
    ownerUserId: text("owner_user_id").references(() => users.id, { onDelete: "set null" }),
    name: text("name").notNull(),
    summary: text("summary").notNull(),
    description: text("description").notNull(),
    author: text("author").notNull(),
    homepage: text("homepage"),
    repositoryUrl: text("repository_url"),
    runtime: text("runtime", { enum: ["declarative", "js", "ts", "wasm"] }).notNull(),
    capabilitiesJson: text("capabilities_json").notNull(),
    hostPatternsJson: text("host_patterns_json").notNull(),
    latestVersion: text("latest_version").notNull(),
    riskLevel: text("risk_level", { enum: ["safe", "review_required"] }).notNull(),
    status: text("status", { enum: ["published", "pending_review", "rejected", "archived"] })
      .notNull()
      .default("published"),
    isOfficial: integer("is_official", { mode: "boolean" }).notNull().default(false),
    downloadCount: integer("download_count").notNull().default(0),
    createdAt: text("created_at").notNull(),
    updatedAt: text("updated_at").notNull(),
  },
  (table) => [
    index("plugins_status_idx").on(table.status),
    index("plugins_runtime_idx").on(table.runtime),
    index("plugins_risk_level_idx").on(table.riskLevel),
    index("plugins_owner_idx").on(table.ownerUserId),
  ],
)

export const pluginVersions = sqliteTable(
  "plugin_versions",
  {
    id: text("id").primaryKey(),
    pluginId: text("plugin_id")
      .notNull()
      .references(() => plugins.id, { onDelete: "cascade" }),
    version: text("version").notNull(),
    changelog: text("changelog").notNull().default(""),
    manifestJson: text("manifest_json").notNull(),
    permissionsJson: text("permissions_json").notNull(),
    settingsSchemaJson: text("settings_schema_json"),
    r2Key: text("r2_key").notNull(),
    sha256: text("sha256").notNull(),
    archiveSizeBytes: integer("archive_size_bytes").notNull(),
    riskLevel: text("risk_level", { enum: ["safe", "review_required"] }).notNull(),
    reviewStatus: text("review_status", {
      enum: ["approved", "pending_review", "rejected"],
    }).notNull(),
    reviewNotes: text("review_notes"),
    reviewedByUserId: text("reviewed_by_user_id").references(() => users.id, {
      onDelete: "set null",
    }),
    downloadCount: integer("download_count").notNull().default(0),
    createdAt: text("created_at").notNull(),
  },
  (table) => [
    uniqueIndex("plugin_versions_plugin_version_idx").on(table.pluginId, table.version),
    index("plugin_versions_review_status_idx").on(table.reviewStatus),
  ],
)

export const pluginAuditLogs = sqliteTable(
  "plugin_audit_logs",
  {
    id: text("id").primaryKey(),
    pluginId: text("plugin_id")
      .notNull()
      .references(() => plugins.id, { onDelete: "cascade" }),
    version: text("version").notNull(),
    actorUserId: text("actor_user_id").references(() => users.id, { onDelete: "set null" }),
    action: text("action").notNull(),
    detail: text("detail").notNull(),
    createdAt: text("created_at").notNull(),
  },
  (table) => [index("plugin_audit_logs_plugin_idx").on(table.pluginId)],
)

export const pluginArchiveChunks = sqliteTable(
  "plugin_archive_chunks",
  {
    archiveKey: text("archive_key").notNull(),
    chunkIndex: integer("chunk_index").notNull(),
    chunkCount: integer("chunk_count").notNull(),
    chunkBase64: text("chunk_base64").notNull(),
    sha256: text("sha256").notNull(),
    totalBytes: integer("total_bytes").notNull(),
    createdAt: text("created_at").notNull(),
  },
  (table) => [
    primaryKey({ columns: [table.archiveKey, table.chunkIndex] }),
    index("plugin_archive_chunks_key_idx").on(table.archiveKey),
  ],
)

export type UserRow = typeof users.$inferSelect
export type PluginRow = typeof plugins.$inferSelect
export type PluginVersionRow = typeof pluginVersions.$inferSelect
export type PluginAuditLogRow = typeof pluginAuditLogs.$inferSelect
export type PluginArchiveChunkRow = typeof pluginArchiveChunks.$inferSelect
