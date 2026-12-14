import { and, desc, eq, sql } from "drizzle-orm"

import { analyzePermissionRisk } from "@adm/plugin-contract"
import type {
  PermissionRiskReport,
  PluginCapability,
  PluginManifest,
  PluginPermissions,
  PluginRiskLevel,
  PluginRuntime,
  PluginSettingsSchema,
  RegistryIndexPayload,
  RegistryPluginSummary,
} from "@adm/plugin-contract"

import type { AdmDatabase } from "../client.js"
import { pluginAuditLogs, plugins, pluginVersions } from "../schema.js"
import type { PluginAuditLogRow, PluginRow, PluginVersionRow } from "../schema.js"

export type PluginSortOption = "downloads" | "updated" | "name"

export interface PluginListFilter {
  q?: string
  runtime?: PluginRuntime
  capability?: PluginCapability
  risk?: PluginRiskLevel
  sort?: PluginSortOption
  limit?: number
  includeUnpublished?: boolean
}

export interface PluginDetailView {
  plugin: RegistryPluginSummary
  latestManifest: PluginManifest | null
  latestPermissions: PluginPermissions
  latestRiskReport: PermissionRiskReport
  latestSettingsSchema: PluginSettingsSchema | null
  versions: PluginVersionView[]
  auditLogs: PluginAuditLogRow[]
}

export interface PluginVersionView {
  id: string
  pluginId: string
  version: string
  changelog: string
  r2Key: string
  sha256: string
  archiveSizeBytes: number
  riskLevel: PluginRiskLevel
  reviewStatus: "approved" | "pending_review" | "rejected"
  reviewNotes: string | null
  downloadCount: number
  createdAt: string
}

export function safeParseJson<T>(raw: string | null | undefined, fallback: T): T {
  if (!raw) {
    return fallback
  }
  try {
    return JSON.parse(raw) as T
  } catch {
    return fallback
  }
}

function parseSemverParts(ver: string): number[] {
  return (
    ver
      .split("-")[0]
      ?.split(".")
      .map((part) => Number.parseInt(part, 10) || 0) ?? [0, 0, 0]
  )
}

export function compareSemverDesc(a: string, b: string): number {
  const pa = parseSemverParts(a)
  const pb = parseSemverParts(b)
  for (let i = 0; i < 3; i += 1) {
    const diff = (pb[i] ?? 0) - (pa[i] ?? 0)
    if (diff !== 0) {
      return diff
    }
  }
  return b.localeCompare(a)
}

export function mapPluginRowToSummary(row: PluginRow, originBase = ""): RegistryPluginSummary {
  const capabilities = safeParseJson<PluginCapability[]>(row.capabilitiesJson, [])
  const hostPatterns = safeParseJson<string[]>(row.hostPatternsJson, [])
  const encodedId = encodeURIComponent(row.id)

  return {
    id: row.id,
    name: row.name,
    summary: row.summary,
    description: row.description,
    author: row.author,
    homepage: row.homepage,
    repositoryUrl: row.repositoryUrl,
    runtime: row.runtime,
    capabilities,
    hostPatterns,
    latestVersion: row.latestVersion,
    riskLevel: row.riskLevel,
    status: row.status,
    isOfficial: row.isOfficial,
    downloadCount: row.downloadCount,
    updatedAt: row.updatedAt,
    downloadUrl: `${originBase}/api/v1/plugins/${encodedId}/download`,
  }
}

export function filterAndSortPluginSummaries(
  items: RegistryPluginSummary[],
  filter: PluginListFilter,
): RegistryPluginSummary[] {
  const query = filter.q?.trim().toLowerCase() ?? ""

  const filtered = items.filter((item) => {
    if (!filter.includeUnpublished && item.status !== "published") {
      return false
    }
    if (filter.runtime && item.runtime !== filter.runtime) {
      return false
    }
    if (filter.capability && !item.capabilities.includes(filter.capability)) {
      return false
    }
    if (filter.risk && item.riskLevel !== filter.risk) {
      return false
    }
    if (query.length > 0) {
      const haystack = [
        item.id,
        item.name,
        item.summary,
        item.description,
        item.author,
        ...item.hostPatterns,
        ...item.capabilities,
      ]
        .join(" ")
        .toLowerCase()
      if (!haystack.includes(query)) {
        return false
      }
    }
    return true
  })

  const sortBy = filter.sort ?? "downloads"
  return filtered.toSorted((a, b) => {
    if (sortBy === "name") {
      return a.name.localeCompare(b.name)
    }
    if (sortBy === "updated") {
      return b.updatedAt.localeCompare(a.updatedAt)
    }
    if (b.downloadCount !== a.downloadCount) {
      return b.downloadCount - a.downloadCount
    }
    return a.name.localeCompare(b.name)
  })
}

export async function listPlugins(
  db: AdmDatabase,
  filter: PluginListFilter = {},
  originBase = "",
): Promise<RegistryPluginSummary[]> {
  const rows = filter.includeUnpublished
    ? await db.select().from(plugins).orderBy(desc(plugins.downloadCount))
    : await db.select().from(plugins).where(eq(plugins.status, "published")).orderBy(desc(plugins.downloadCount))

  const mapped = rows.map((row) => mapPluginRowToSummary(row, originBase))
  const sorted = filterAndSortPluginSummaries(mapped, filter)
  return filter.limit && filter.limit > 0 ? sorted.slice(0, filter.limit) : sorted
}

export async function buildRegistryIndex(
  db: AdmDatabase,
  filter: PluginListFilter = {},
  originBase = "",
): Promise<RegistryIndexPayload> {
  const items = await listPlugins(db, { ...filter, includeUnpublished: false }, originBase)
  return {
    schemaVersion: 1,
    generatedAt: new Date().toISOString(),
    total: items.length,
    plugins: items,
  }
}

export async function getPluginDetail(
  db: AdmDatabase,
  pluginId: string,
  originBase = "",
): Promise<PluginDetailView | null> {
  const pluginRows = await db.select().from(plugins).where(eq(plugins.id, pluginId)).limit(1)
  const pluginRow = pluginRows[0]
  if (!pluginRow) {
    return null
  }

  const versionRows = await db.select().from(pluginVersions).where(eq(pluginVersions.pluginId, pluginId))

  const sortedVersions = versionRows.toSorted((a, b) => compareSemverDesc(a.version, b.version))
  const activeVersion = sortedVersions.find((v) => v.version === pluginRow.latestVersion) ?? sortedVersions[0]

  const latestManifest = activeVersion ? safeParseJson<PluginManifest | null>(activeVersion.manifestJson, null) : null
  const latestPermissions = activeVersion ? safeParseJson<PluginPermissions>(activeVersion.permissionsJson, {}) : {}
  const latestSettingsSchema = activeVersion
    ? safeParseJson<PluginSettingsSchema | null>(activeVersion.settingsSchemaJson, null)
    : null
  const latestRiskReport = latestManifest
    ? analyzePermissionRisk(latestManifest)
    : {
        riskLevel: pluginRow.riskLevel,
        findings: [],
        requiresManualReview: pluginRow.riskLevel === "review_required",
      }

  const logs = await db
    .select()
    .from(pluginAuditLogs)
    .where(eq(pluginAuditLogs.pluginId, pluginId))
    .orderBy(desc(pluginAuditLogs.createdAt))
    .limit(20)

  return {
    plugin: mapPluginRowToSummary(pluginRow, originBase),
    latestManifest,
    latestPermissions,
    latestRiskReport,
    latestSettingsSchema,
    versions: sortedVersions.map((v) => ({
      id: v.id,
      pluginId: v.pluginId,
      version: v.version,
      changelog: v.changelog,
      r2Key: v.r2Key,
      sha256: v.sha256,
      archiveSizeBytes: v.archiveSizeBytes,
      riskLevel: v.riskLevel,
      reviewStatus: v.reviewStatus,
      reviewNotes: v.reviewNotes,
      downloadCount: v.downloadCount,
      createdAt: v.createdAt,
    })),
    auditLogs: logs,
  }
}

export async function getDownloadableVersion(
  db: AdmDatabase,
  pluginId: string,
  requestedVersion?: string,
): Promise<{ plugin: PluginRow; version: PluginVersionRow } | null> {
  const pluginRows = await db.select().from(plugins).where(eq(plugins.id, pluginId)).limit(1)
  const pluginRow = pluginRows[0]
  if (!pluginRow || pluginRow.status !== "published") {
    return null
  }

  const targetVersion = requestedVersion?.trim() || pluginRow.latestVersion
  const versionRows = await db
    .select()
    .from(pluginVersions)
    .where(
      and(
        eq(pluginVersions.pluginId, pluginId),
        eq(pluginVersions.version, targetVersion),
        eq(pluginVersions.reviewStatus, "approved"),
      ),
    )
    .limit(1)

  const versionRow = versionRows[0]
  if (!versionRow) {
    return null
  }
  return { plugin: pluginRow, version: versionRow }
}

export async function recordPluginDownload(db: AdmDatabase, pluginId: string, versionId: string): Promise<void> {
  await db
    .update(plugins)
    .set({
      downloadCount: sql`${plugins.downloadCount} + 1`,
    })
    .where(eq(plugins.id, pluginId))

  await db
    .update(pluginVersions)
    .set({
      downloadCount: sql`${pluginVersions.downloadCount} + 1`,
    })
    .where(eq(pluginVersions.id, versionId))
}
