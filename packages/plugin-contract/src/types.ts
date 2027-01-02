export type JsonPrimitive = string | number | boolean | null
export type JsonValue = JsonPrimitive | JsonValue[] | { [key: string]: JsonValue }

export type PluginRuntime = "declarative" | "js" | "ts" | "wasm" | "sidecar"

export type PluginCapability =
  | "capture"
  | "resolve_url"
  | "download_hooks"
  | "transfer_executor"
  | "subtitle_provider"
  | "publish"
  | "ui"

export type PluginRiskLevel = "safe" | "review_required"

export type PluginPublishStatus = "published" | "pending_review" | "rejected" | "archived"

export type PluginReviewStatus = "approved" | "pending_review" | "rejected"

export interface PluginPermissions {
  network?: {
    domains: string[]
  }
  fs?: {
    plugin_data?: boolean
    download_artifacts?: boolean
  }
  process?: {
    programs: string[]
  }
  publish?: {
    platforms: string[]
  }
}

export interface SettingsPropertySchema {
  type?: string | string[]
  title?: string
  description?: string
  default?: JsonValue
  enum?: JsonValue[]
  minimum?: number
  maximum?: number
  minLength?: number
  maxLength?: number
}

export interface PluginSettingsSchema {
  $schema?: string
  type?: string
  additionalProperties?: boolean
  properties?: Record<string, SettingsPropertySchema>
  required?: string[]
}

export interface PluginManifest {
  $schema?: string
  schema_version: 1 | 2
  id: string
  name: string
  version: string
  description?: string
  author?: string
  homepage?: string
  runtime: PluginRuntime
  entry?: string
  priority?: number
  host_patterns?: string[]
  capabilities: PluginCapability[]
  permissions?: PluginPermissions
  capture?: Record<string, JsonValue>
  settings_schema?: PluginSettingsSchema
  license?: string
  engines?: { adm?: string }
  wit_version?: "0.1.0" | "0.2.0"
  provides?: string[]
  dependencies?: Record<string, string>
  optional_dependencies?: Record<string, string>
  requires_tools?: string[]
  sidecar?: {
    command: string
    args?: string[]
    env_allowlist?: string[]
  }
  integrity?: string
}

export interface SensitivePermissionFinding {
  category: "network" | "fs" | "process" | "publish"
  scope: string[]
  reason: string
}

export interface PermissionRiskReport {
  riskLevel: PluginRiskLevel
  findings: SensitivePermissionFinding[]
  requiresManualReview: boolean
}

export interface ManifestValidationIssue {
  instanceLocation: string
  keywordLocation: string
  error: string
}

export type ManifestValidationResult =
  | {
      valid: true
      manifest: PluginManifest
      issues: []
    }
  | {
      valid: false
      manifest: null
      issues: ManifestValidationIssue[]
    }

export interface PluginArchiveInspection {
  manifest: PluginManifest
  manifestRaw: string
  risk: PermissionRiskReport
  sha256: string
  sizeBytes: number
  filePaths: string[]
}

export interface RegistryPluginSummary {
  id: string
  name: string
  summary: string
  description: string
  author: string
  homepage: string | null
  repositoryUrl: string | null
  runtime: PluginRuntime
  capabilities: PluginCapability[]
  hostPatterns: string[]
  latestVersion: string
  riskLevel: PluginRiskLevel
  status: PluginPublishStatus
  isOfficial: boolean
  downloadCount: number
  updatedAt: string
  downloadUrl: string
}

export interface RegistryIndexPayload {
  schemaVersion: 1
  generatedAt: string
  total: number
  plugins: RegistryPluginSummary[]
}
