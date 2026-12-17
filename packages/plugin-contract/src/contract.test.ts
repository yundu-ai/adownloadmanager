import { readFileSync } from "node:fs"
import { dirname, resolve } from "node:path"
import { fileURLToPath } from "node:url"

import { strToU8, zipSync } from "fflate"
import { describe, expect, it } from "vitest"

import {
  analyzePermissionRisk,
  inspectPluginArchive,
  PLUGIN_SCHEMA_NAMES,
  PLUGIN_SCHEMAS,
  PluginArchiveError,
  validatePluginManifest,
} from "./index.js"
import { MANIFEST_SCHEMA_URL } from "./site.js"

const testDir = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(testDir, "../../..")

describe("@adm/plugin-contract", () => {
  it("bundles all root /schemas/plugin/*.schema.json files", () => {
    expect(PLUGIN_SCHEMA_NAMES).toContain("manifest.schema.json")
    expect(PLUGIN_SCHEMAS["manifest.schema.json"]).toBeDefined()
    expect(PLUGIN_SCHEMAS["manifest.schema.json"].$id).toBe(MANIFEST_SCHEMA_URL)
  })

  it("validates the real builtin.douyin manifest under Draft 2020-12", () => {
    const raw = readFileSync(resolve(repoRoot, "plugins/builtin/douyin/manifest.json"), "utf8")
    const parsed = JSON.parse(raw)
    const result = validatePluginManifest(parsed)
    expect(result.valid).toBe(true)
    if (result.valid) {
      expect(result.manifest.id).toBe("builtin.douyin")
      expect(result.manifest.runtime).toBe("ts")
      const risk = analyzePermissionRisk(result.manifest)
      expect(risk.riskLevel).toBe("safe")
      expect(risk.findings).toHaveLength(0)
    }
  })

  it("rejects invalid plugin IDs and missing entry for js/wasm runtimes", () => {
    const badId = validatePluginManifest({
      schema_version: 1,
      id: "Invalid_ID",
      name: "Bad",
      version: "1.0.0",
      runtime: "declarative",
      capabilities: ["capture"],
    })
    expect(badId.valid).toBe(false)

    const missingEntry = validatePluginManifest({
      schema_version: 1,
      id: "community.missing-entry",
      name: "Missing Entry",
      version: "1.0.0",
      runtime: "js",
      capabilities: ["capture"],
    })
    expect(missingEntry.valid).toBe(false)
  })

  it("flags sensitive permissions as review_required", () => {
    const result = validatePluginManifest({
      schema_version: 1,
      id: "community.media-resolver",
      name: "Media Resolver",
      version: "0.2.0",
      runtime: "wasm",
      entry: "plugin.wasm",
      capabilities: ["resolve_url", "download_hooks"],
      permissions: {
        network: { domains: ["api.example.com"] },
        process: { programs: ["ffmpeg"] },
      },
    })
    expect(result.valid).toBe(true)
    if (result.valid) {
      const risk = analyzePermissionRisk(result.manifest)
      expect(risk.riskLevel).toBe("review_required")
      expect(risk.requiresManualReview).toBe(true)
      expect(risk.findings.map((f) => f.category)).toEqual(["network", "process"])
    }
  })

  it("inspects a valid ZIP plugin archive including nested single root folder", async () => {
    const manifest = {
      schema_version: 1,
      id: "community.sample-rule",
      name: "Sample Site Rule",
      version: "1.0.0",
      runtime: "js",
      entry: "plugin.js",
      capabilities: ["capture"],
      host_patterns: ["example.com"],
    }
    const zip = zipSync({
      "sample-plugin/manifest.json": strToU8(JSON.stringify(manifest)),
      "sample-plugin/plugin.js": strToU8("export function enrichCapture() { return {}; }"),
    })

    const inspection = await inspectPluginArchive(zip)
    expect(inspection.manifest.id).toBe("community.sample-rule")
    expect(inspection.risk.riskLevel).toBe("safe")
    expect(inspection.sha256).toMatch(/^[a-f0-9]{64}$/)
    expect(inspection.filePaths).toEqual(["manifest.json", "plugin.js"])
  })

  it("rejects archives with path traversal or missing declared entry", async () => {
    const traversalZip = zipSync({
      "../evil.txt": strToU8("boom"),
    })
    await expect(inspectPluginArchive(traversalZip)).rejects.toMatchObject({
      name: "PluginArchiveError",
      code: "PATH_TRAVERSAL",
    })

    const missingEntryZip = zipSync({
      "manifest.json": strToU8(
        JSON.stringify({
          schema_version: 1,
          id: "community.broken-js",
          name: "Broken JS",
          version: "1.0.0",
          runtime: "js",
          entry: "missing.js",
          capabilities: ["capture"],
        }),
      ),
    })
    await expect(inspectPluginArchive(missingEntryZip)).rejects.toBeInstanceOf(PluginArchiveError)
    await expect(inspectPluginArchive(missingEntryZip)).rejects.toMatchObject({
      code: "MISSING_ENTRY",
    })
  })

  it("blocks __MACOSX entry-count bypass, zip-bomb originalSize, and invalid UTF-8 manifest", async () => {
    const validManifest = strToU8(
      JSON.stringify({
        schema_version: 1,
        id: "community.zip-guard",
        name: "Zip Guard",
        version: "1.0.0",
        runtime: "declarative",
        capabilities: ["capture"],
      }),
    )

    // 1) __MACOSX/ entries count toward MAX_PLUGIN_ARCHIVE_FILES limit
    const manyMacOsxEntries: Record<string, Uint8Array> = {
      "manifest.json": validManifest,
    }
    for (let i = 0; i < 205; i += 1) {
      manyMacOsxEntries[`__MACOSX/junk-${i}`] = new Uint8Array([1])
    }
    const macOsxZip = zipSync(manyMacOsxEntries)
    await expect(inspectPluginArchive(macOsxZip)).rejects.toMatchObject({
      name: "PluginArchiveError",
      code: "TOO_MANY_FILES",
    })

    // 2) Highly compressible payload exceeding 25 MiB originalSize is rejected pre-decompression
    const bombPayload = new Uint8Array(26 * 1024 * 1024)
    const bombZip = zipSync(
      {
        "manifest.json": validManifest,
        "__MACOSX/bomb.bin": bombPayload,
      },
      { level: 9 },
    )
    expect(bombZip.byteLength).toBeLessThan(1024 * 1024)
    await expect(inspectPluginArchive(bombZip)).rejects.toMatchObject({
      name: "PluginArchiveError",
      code: "UNCOMPRESSED_TOO_LARGE",
    })

    // 3) Invalid UTF-8 manifest.json throws PluginArchiveError instead of raw TypeError
    const badUtf8Zip = zipSync({
      "manifest.json": new Uint8Array([0xff, 0xfe, 0x80]),
    })
    await expect(inspectPluginArchive(badUtf8Zip)).rejects.toBeInstanceOf(PluginArchiveError)
    await expect(inspectPluginArchive(badUtf8Zip)).rejects.toMatchObject({
      code: "INVALID_MANIFEST",
    })
  })
})
