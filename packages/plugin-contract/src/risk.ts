import type { PermissionRiskReport, PluginManifest, SensitivePermissionFinding } from "./types.js"

export function analyzePermissionRisk(manifest: PluginManifest): PermissionRiskReport {
  const findings: SensitivePermissionFinding[] = []
  const permissions = manifest.permissions

  if (permissions?.network && permissions.network.domains.length > 0) {
    findings.push({
      category: "network",
      scope: permissions.network.domains,
      reason: `Requests outbound network access to ${permissions.network.domains.join(", ")}.`,
    })
  }

  if (permissions?.fs) {
    const fsScopes: string[] = []
    if (permissions.fs.plugin_data) {
      fsScopes.push("plugin_data")
    }
    if (permissions.fs.download_artifacts) {
      fsScopes.push("download_artifacts")
    }
    if (fsScopes.length > 0) {
      findings.push({
        category: "fs",
        scope: fsScopes,
        reason: `Requests local filesystem access (${fsScopes.join(", ")}).`,
      })
    }
  }

  if (permissions?.process && permissions.process.programs.length > 0) {
    findings.push({
      category: "process",
      scope: permissions.process.programs,
      reason: `Requests spawning external programs: ${permissions.process.programs.join(", ")}.`,
    })
  }

  if (permissions?.publish && permissions.publish.platforms.length > 0) {
    findings.push({
      category: "publish",
      scope: permissions.publish.platforms,
      reason: `Requests publish adapter access for: ${permissions.publish.platforms.join(", ")}.`,
    })
  }

  const requiresManualReview = findings.length > 0
  return {
    riskLevel: requiresManualReview ? "review_required" : "safe",
    findings,
    requiresManualReview,
  }
}
