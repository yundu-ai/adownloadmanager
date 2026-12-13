import { and, desc, eq } from "drizzle-orm"

import { analyzePermissionRisk } from "@adm/plugin-contract"
import type {
  PermissionRiskReport,
  PluginManifest,
  PluginPermissions,
  PluginRiskLevel,
  PluginRuntime,
  RegistryPluginSummary,
} from "@adm/plugin-contract"

import type { AdmDatabase } from "../client.js"
import { pluginAuditLogs, plugins, pluginVersions } from "../schema.js"
import type { UserRow } from "../schema.js"
import { mapPluginRowToSummary, safeParseJson } from "./plugins.js"

export interface SubmitPluginVersionInput {
  uploader: UserRow
  manifest: PluginManifest
  manifestRaw: string
  summary?: string
  changelog?: string
  repositoryUrl?: string | null
  r2Key: string
  sha256: string
  archiveSizeBytes: number
}

export interface PendingReviewItem {
  versionId: string
  pluginId: string
  pluginName: string
  author: string
  runtime: PluginRuntime
  version: string
  riskLevel: PluginRiskLevel
  permissions: PluginPermissions
  riskReport: PermissionRiskReport
  sha256: string
  archiveSizeBytes: number
  createdAt: string
}

export async function submitPluginVersion(
  db: AdmDatabase,
  input: SubmitPluginVersionInput,
): Promise<{
  pluginId: string
  version: string
  reviewStatus: "approved" | "pending_review"
  riskReport: PermissionRiskReport
}> {
  const { manifest, uploader } = input
  const riskReport = analyzePermissionRisk(manifest)
  const reviewStatus = riskReport.requiresManualReview ? "pending_review" : "approved"
  const nowIso = new Date().toISOString()

  const existingPluginRows = await db.select().from(plugins).where(eq(plugins.id, manifest.id)).limit(1)
  const existingPlugin = existingPluginRows[0]

  if (existingPlugin) {
    const isOwner = existingPlugin.ownerUserId === uploader.id
    const isAdmin = uploader.role === "admin"
    if (!isOwner && !isAdmin) {
      throw new Error(`Plugin ID "${manifest.id}" is already owned by another publisher.`)
    }

    const dupVersion = await db
      .select({ id: pluginVersions.id })
      .from(pluginVersions)
      .where(and(eq(pluginVersions.pluginId, manifest.id), eq(pluginVersions.version, manifest.version)))
      .limit(1)

    if (dupVersion[0]) {
      throw new Error(`Version "${manifest.version}" of plugin "${manifest.id}" already exists.`)
    }

    if (reviewStatus === "approved") {
      await db
        .update(plugins)
        .set({
          name: manifest.name,
          summary: (input.summary || manifest.description || manifest.name).slice(0, 200),
          description: manifest.description || existingPlugin.description,
          author: manifest.author || uploader.name || uploader.login,
          homepage: manifest.homepage ?? existingPlugin.homepage,
          repositoryUrl: input.repositoryUrl ?? existingPlugin.repositoryUrl,
          runtime: manifest.runtime,
          capabilitiesJson: JSON.stringify(manifest.capabilities),
          hostPatternsJson: JSON.stringify(manifest.host_patterns ?? []),
          latestVersion: manifest.version,
          riskLevel: riskReport.riskLevel,
          status: "published",
          updatedAt: nowIso,
        })
        .where(eq(plugins.id, manifest.id))
    } else {
      await db
        .update(plugins)
        .set({
          updatedAt: nowIso,
        })
        .where(eq(plugins.id, manifest.id))
    }
  } else {
    const summaryText = (input.summary || manifest.description || manifest.name).slice(0, 200)
    await db.insert(plugins).values({
      id: manifest.id,
      ownerUserId: uploader.id,
      name: manifest.name,
      summary: summaryText,
      description: manifest.description || summaryText,
      author: manifest.author || uploader.name || uploader.login,
      homepage: manifest.homepage ?? null,
      repositoryUrl: input.repositoryUrl ?? null,
      runtime: manifest.runtime,
      capabilitiesJson: JSON.stringify(manifest.capabilities),
      hostPatternsJson: JSON.stringify(manifest.host_patterns ?? []),
      latestVersion: manifest.version,
      riskLevel: riskReport.riskLevel,
      status: reviewStatus === "approved" ? "published" : "pending_review",
      isOfficial: uploader.role === "admin" && manifest.id.startsWith("builtin."),
      downloadCount: 0,
      createdAt: nowIso,
      updatedAt: nowIso,
    })
  }

  const versionId = crypto.randomUUID()
  await db.insert(pluginVersions).values({
    id: versionId,
    pluginId: manifest.id,
    version: manifest.version,
    changelog: input.changelog?.trim() || "Initial release.",
    manifestJson: input.manifestRaw,
    permissionsJson: JSON.stringify(manifest.permissions ?? {}),
    settingsSchemaJson: manifest.settings_schema ? JSON.stringify(manifest.settings_schema) : null,
    r2Key: input.r2Key,
    sha256: input.sha256,
    archiveSizeBytes: input.archiveSizeBytes,
    riskLevel: riskReport.riskLevel,
    reviewStatus,
    reviewNotes:
      reviewStatus === "approved"
        ? "Auto-approved: zero sensitive permissions declared."
        : "Queued for manual review due to sensitive permission declarations.",
    reviewedByUserId: null,
    downloadCount: 0,
    createdAt: nowIso,
  })

  await db.insert(pluginAuditLogs).values({
    id: crypto.randomUUID(),
    pluginId: manifest.id,
    version: manifest.version,
    actorUserId: uploader.id,
    action: reviewStatus === "approved" ? "published_auto" : "submitted_for_review",
    detail:
      reviewStatus === "approved"
        ? `Uploaded by @${uploader.login} and auto-published (no sensitive permissions).`
        : `Uploaded by @${uploader.login} and queued for review (${riskReport.findings.map((f) => f.category).join(", ")}).`,
    createdAt: nowIso,
  })

  return {
    pluginId: manifest.id,
    version: manifest.version,
    reviewStatus,
    riskReport,
  }
}

export async function listUserSubmittedPlugins(db: AdmDatabase, userId: string): Promise<RegistryPluginSummary[]> {
  const rows = await db.select().from(plugins).where(eq(plugins.ownerUserId, userId)).orderBy(desc(plugins.updatedAt))
  return rows.map((row) => mapPluginRowToSummary(row))
}

export async function listPendingReviewVersions(db: AdmDatabase): Promise<PendingReviewItem[]> {
  const rows = await db
    .select({
      version: pluginVersions,
      plugin: plugins,
    })
    .from(pluginVersions)
    .innerJoin(plugins, eq(pluginVersions.pluginId, plugins.id))
    .where(eq(pluginVersions.reviewStatus, "pending_review"))
    .orderBy(desc(pluginVersions.createdAt))

  return rows.map(({ version, plugin }) => {
    const manifest = safeParseJson<PluginManifest | null>(version.manifestJson, null)
    const permissions = safeParseJson<PluginPermissions>(version.permissionsJson, {})
    const riskReport = manifest
      ? analyzePermissionRisk(manifest)
      : {
          riskLevel: version.riskLevel,
          findings: [],
          requiresManualReview: true,
        }
    return {
      versionId: version.id,
      pluginId: plugin.id,
      pluginName: plugin.name,
      author: plugin.author,
      runtime: plugin.runtime,
      version: version.version,
      riskLevel: version.riskLevel,
      permissions,
      riskReport,
      sha256: version.sha256,
      archiveSizeBytes: version.archiveSizeBytes,
      createdAt: version.createdAt,
    }
  })
}

export async function reviewPluginVersion(
  db: AdmDatabase,
  input: {
    versionId: string
    reviewer: UserRow
    decision: "approved" | "rejected"
    notes?: string
  },
): Promise<{ pluginId: string; version: string; decision: "approved" | "rejected" }> {
  if (input.reviewer.role !== "admin" && input.reviewer.role !== "reviewer") {
    throw new Error("Reviewer or admin role is required to moderate plugin submissions.")
  }

  const rows = await db
    .select({
      version: pluginVersions,
      plugin: plugins,
    })
    .from(pluginVersions)
    .innerJoin(plugins, eq(pluginVersions.pluginId, plugins.id))
    .where(eq(pluginVersions.id, input.versionId))
    .limit(1)

  const target = rows[0]
  if (!target) {
    throw new Error("Plugin version not found.")
  }

  const nowIso = new Date().toISOString()
  await db
    .update(pluginVersions)
    .set({
      reviewStatus: input.decision,
      reviewNotes: input.notes?.trim() || (input.decision === "approved" ? "Approved." : "Rejected."),
      reviewedByUserId: input.reviewer.id,
    })
    .where(eq(pluginVersions.id, input.versionId))

  if (input.decision === "approved") {
    const manifest = safeParseJson<PluginManifest | null>(target.version.manifestJson, null)
    await db
      .update(plugins)
      .set({
        name: manifest?.name ?? target.plugin.name,
        description: manifest?.description ?? target.plugin.description,
        runtime: manifest?.runtime ?? target.plugin.runtime,
        capabilitiesJson: manifest ? JSON.stringify(manifest.capabilities) : target.plugin.capabilitiesJson,
        hostPatternsJson: manifest ? JSON.stringify(manifest.host_patterns ?? []) : target.plugin.hostPatternsJson,
        latestVersion: target.version.version,
        riskLevel: target.version.riskLevel,
        status: "published",
        updatedAt: nowIso,
      })
      .where(eq(plugins.id, target.plugin.id))
  } else {
    const approvedRows = await db
      .select({ id: pluginVersions.id })
      .from(pluginVersions)
      .where(and(eq(pluginVersions.pluginId, target.plugin.id), eq(pluginVersions.reviewStatus, "approved")))
      .limit(1)

    if (!approvedRows[0]) {
      await db
        .update(plugins)
        .set({
          status: "rejected",
          updatedAt: nowIso,
        })
        .where(eq(plugins.id, target.plugin.id))
    }
  }

  await db.insert(pluginAuditLogs).values({
    id: crypto.randomUUID(),
    pluginId: target.plugin.id,
    version: target.version.version,
    actorUserId: input.reviewer.id,
    action: input.decision === "approved" ? "review_approved" : "review_rejected",
    detail: `Moderated by @${input.reviewer.login}: ${input.notes?.trim() || input.decision}`,
    createdAt: nowIso,
  })

  return {
    pluginId: target.plugin.id,
    version: target.version.version,
    decision: input.decision,
  }
}
