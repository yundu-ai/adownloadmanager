export { createDb } from "./client.js"
export type { AdmDatabase } from "./client.js"
export {
  consumeOAuthState,
  createOAuthState,
  createUserSession,
  generateSecureToken,
  hashSessionToken,
  pruneExpiredAuthRecords,
  resolveSessionUser,
  revokeUserSession,
  upsertGitHubUser,
} from "./queries/auth.js"
export type { GitHubUserProfile } from "./queries/auth.js"
export {
  buildRegistryIndex,
  compareSemverDesc,
  filterAndSortPluginSummaries,
  getDownloadableVersion,
  getPluginDetail,
  listPlugins,
  mapPluginRowToSummary,
  recordPluginDownload,
} from "./queries/plugins.js"
export type { PluginDetailView, PluginListFilter, PluginSortOption, PluginVersionView } from "./queries/plugins.js"
export {
  listPendingReviewVersions,
  listUserSubmittedPlugins,
  reviewPluginVersion,
  submitPluginVersion,
} from "./queries/submissions.js"
export type { PendingReviewItem, SubmitPluginVersionInput } from "./queries/submissions.js"
export {
  D1_ARCHIVE_CHUNK_BYTES,
  getPluginArchiveFromD1,
  putPluginArchiveToD1,
  reassembleArchiveFromBase64Chunks,
  splitArchiveIntoBase64Chunks,
} from "./queries/archives.js"
export type { StoredPluginArchive } from "./queries/archives.js"
export * from "./schema.js"
