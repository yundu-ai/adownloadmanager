import { unzipSync } from "fflate"

import { analyzePermissionRisk } from "./risk.js"
import type { PluginArchiveInspection } from "./types.js"
import { parseAndValidateManifestJson } from "./validator.js"

export const MAX_PLUGIN_ARCHIVE_BYTES = 10 * 1024 * 1024
export const MAX_PLUGIN_UNCOMPRESSED_BYTES = 25 * 1024 * 1024
export const MAX_PLUGIN_ARCHIVE_FILES = 200

export class PluginArchiveError extends Error {
  readonly code: string
  readonly details?: unknown

  constructor(code: string, message: string, details?: unknown) {
    super(message)
    this.name = "PluginArchiveError"
    this.code = code
    this.details = details
  }
}

export async function sha256Hex(bytes: Uint8Array): Promise<string> {
  const copy = new Uint8Array(bytes.byteLength)
  copy.set(bytes)
  const digest = await crypto.subtle.digest("SHA-256", copy)
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("")
}

function normalizeArchiveEntryPath(rawPath: string): string {
  const normalized = rawPath.replaceAll("\\", "/")
  if (normalized.startsWith("/") || normalized.includes("\0") || /^[A-Za-z]:/.test(normalized)) {
    throw new PluginArchiveError("UNSAFE_PATH", `Archive entry "${rawPath}" uses a disallowed absolute path.`)
  }
  const segments = normalized.split("/").filter((seg) => seg.length > 0)
  if (segments.some((seg) => seg === "." || seg === "..")) {
    throw new PluginArchiveError("PATH_TRAVERSAL", `Archive entry "${rawPath}" contains path traversal segments.`)
  }
  return segments.join("/")
}

function stripSingleRootDirectory(entries: Map<string, Uint8Array>): Map<string, Uint8Array> {
  if (entries.has("manifest.json")) {
    return entries
  }
  const topSegments = new Set<string>()
  for (const key of entries.keys()) {
    const first = key.split("/")[0]
    if (first) {
      topSegments.add(first)
    }
  }
  if (topSegments.size !== 1) {
    return entries
  }
  const [prefix] = topSegments
  if (!prefix || !entries.has(`${prefix}/manifest.json`)) {
    return entries
  }
  const stripped = new Map<string, Uint8Array>()
  const prefixWithSlash = `${prefix}/`
  for (const [key, value] of entries.entries()) {
    if (key.startsWith(prefixWithSlash)) {
      stripped.set(key.slice(prefixWithSlash.length), value)
    }
  }
  return stripped
}

export async function inspectPluginArchive(bytes: Uint8Array): Promise<PluginArchiveInspection> {
  if (bytes.byteLength === 0) {
    throw new PluginArchiveError("EMPTY_ARCHIVE", "Uploaded plugin archive is empty.")
  }
  if (bytes.byteLength > MAX_PLUGIN_ARCHIVE_BYTES) {
    throw new PluginArchiveError(
      "ARCHIVE_TOO_LARGE",
      `Plugin archive exceeds the ${Math.floor(MAX_PLUGIN_ARCHIVE_BYTES / (1024 * 1024))} MiB size limit.`,
    )
  }

  let totalEntryCount = 0
  let declaredUncompressed = 0
  let unzipped: Record<string, Uint8Array>
  try {
    unzipped = unzipSync(bytes, {
      filter(file) {
        if (file.name.endsWith("/")) {
          return false
        }
        totalEntryCount += 1
        if (totalEntryCount > MAX_PLUGIN_ARCHIVE_FILES) {
          throw new PluginArchiveError(
            "TOO_MANY_FILES",
            `Plugin archive contains more than ${MAX_PLUGIN_ARCHIVE_FILES} files.`,
          )
        }
        declaredUncompressed += file.originalSize
        if (declaredUncompressed > MAX_PLUGIN_UNCOMPRESSED_BYTES) {
          throw new PluginArchiveError(
            "UNCOMPRESSED_TOO_LARGE",
            "Uncompressed plugin contents exceed the 25 MiB safety cap.",
          )
        }
        const cleanPath = normalizeArchiveEntryPath(file.name)
        if (
          !cleanPath ||
          cleanPath.startsWith("__MACOSX/") ||
          cleanPath.endsWith("/.DS_Store") ||
          cleanPath === ".DS_Store"
        ) {
          return false
        }
        return true
      },
    })
  } catch (error) {
    if (error instanceof PluginArchiveError) {
      throw error
    }
    throw new PluginArchiveError(
      "INVALID_ZIP",
      error instanceof Error ? `Failed to read ZIP archive: ${error.message}` : "Invalid ZIP archive.",
    )
  }

  const rawEntries = new Map<string, Uint8Array>()
  let totalUncompressed = 0

  for (const [rawName, data] of Object.entries(unzipped)) {
    if (rawName.endsWith("/")) {
      continue
    }
    const cleanPath = normalizeArchiveEntryPath(rawName)
    if (
      !cleanPath ||
      cleanPath.startsWith("__MACOSX/") ||
      cleanPath.endsWith("/.DS_Store") ||
      cleanPath === ".DS_Store"
    ) {
      continue
    }
    totalUncompressed += data.byteLength
    if (totalUncompressed > MAX_PLUGIN_UNCOMPRESSED_BYTES) {
      throw new PluginArchiveError(
        "UNCOMPRESSED_TOO_LARGE",
        "Uncompressed plugin contents exceed the 25 MiB safety cap.",
      )
    }
    rawEntries.set(cleanPath, data)
    if (rawEntries.size > MAX_PLUGIN_ARCHIVE_FILES) {
      throw new PluginArchiveError(
        "TOO_MANY_FILES",
        `Plugin archive contains more than ${MAX_PLUGIN_ARCHIVE_FILES} files.`,
      )
    }
  }

  const files = stripSingleRootDirectory(rawEntries)
  const manifestBytes = files.get("manifest.json")
  if (!manifestBytes) {
    throw new PluginArchiveError("MISSING_MANIFEST", "Plugin archive must include a manifest.json at the archive root.")
  }

  let manifestRaw: string
  try {
    manifestRaw = new TextDecoder("utf-8", { fatal: true }).decode(manifestBytes)
  } catch {
    throw new PluginArchiveError("INVALID_MANIFEST", "manifest.json is not valid UTF-8.")
  }
  const validation = parseAndValidateManifestJson(manifestRaw)
  if (!validation.valid) {
    throw new PluginArchiveError(
      "INVALID_MANIFEST",
      "manifest.json failed Draft 2020-12 schema validation.",
      validation.issues,
    )
  }

  const { manifest } = validation
  if (manifest.runtime === "js" || manifest.runtime === "ts" || manifest.runtime === "wasm") {
    const entryPath = manifest.entry ? normalizeArchiveEntryPath(manifest.entry) : ""
    if (!entryPath || !files.has(entryPath)) {
      throw new PluginArchiveError(
        "MISSING_ENTRY",
        `Manifest declares runtime "${manifest.runtime}" with entry "${manifest.entry ?? ""}", which was not found in the archive.`,
      )
    }
  } else if (manifest.runtime === "sidecar") {
    if (!manifest.sidecar?.command?.trim()) {
      throw new PluginArchiveError(
        "INVALID_MANIFEST",
        'Manifest declares runtime "sidecar" but is missing a non-empty sidecar.command.',
      )
    }
  }

  const risk = analyzePermissionRisk(manifest)
  const sha256 = await sha256Hex(bytes)

  return {
    manifest,
    manifestRaw,
    risk,
    sha256,
    sizeBytes: bytes.byteLength,
    filePaths: Array.from(files.keys()).toSorted(),
  }
}
