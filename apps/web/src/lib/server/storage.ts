import { strToU8, zipSync } from "fflate"

import type { PluginVersionRow } from "@adm/db"
import { sha256Hex } from "@adm/plugin-contract"

import { getPluginsBucket } from "./runtime"

export function buildPluginR2Key(pluginId: string, version: string): string {
  return `plugins/${pluginId}/${version}/${pluginId}-${version}.zip`
}

export async function putPluginArchiveToR2(
  r2Key: string,
  bytes: Uint8Array,
  metadata: { pluginId: string; version: string; sha256: string },
): Promise<void> {
  const bucket = getPluginsBucket()
  await bucket.put(r2Key, bytes, {
    httpMetadata: {
      contentType: "application/zip",
    },
    customMetadata: {
      pluginId: metadata.pluginId,
      version: metadata.version,
      sha256: metadata.sha256,
    },
  })
}

function buildSeedFallbackArchive(version: PluginVersionRow): Uint8Array<ArrayBuffer> {
  const files: Record<string, Uint8Array> = {
    "manifest.json": strToU8(version.manifestJson),
    "README.txt": strToU8(
      [
        `ADM Plugin Package: ${version.pluginId} v${version.version}`,
        "",
        "Installation:",
        `1. Extract this directory into <adm_data_dir>/plugins/${version.pluginId}/`,
        "2. Open ADM Desktop -> Settings -> Plugins and click Reload.",
        "3. Approve any declared sensitive permissions before enabling.",
      ].join("\n"),
    ),
  }

  try {
    const parsed = JSON.parse(version.manifestJson) as {
      runtime?: string
      entry?: string
    }
    if (parsed.entry && (parsed.runtime === "js" || parsed.runtime === "ts")) {
      files[parsed.entry] = strToU8(
        `// Reference entry stub for ${version.pluginId} v${version.version}\nexport function captureEnrich(request) {\n  return { suggested_filename: request?.suggested_filename ?? null };\n}\n`,
      )
    }
  } catch {
    // Keep manifest + README if manifest JSON is not parseable
  }

  const zipped = zipSync(files)
  const owned = new Uint8Array(new ArrayBuffer(zipped.byteLength))
  owned.set(zipped)
  return owned
}

export async function getOrMaterializePluginArchive(version: PluginVersionRow): Promise<{
  body: ReadableStream | Uint8Array<ArrayBuffer>
  sha256: string
  sizeBytes: number
  filename: string
}> {
  const bucket = getPluginsBucket()
  const filename = `${version.pluginId}-${version.version}.zip`
  const existing = await bucket.get(version.r2Key)

  if (existing) {
    return {
      body: existing.body,
      sha256: existing.customMetadata?.sha256 || version.sha256,
      sizeBytes: existing.size,
      filename,
    }
  }

  // Materialize seed packages on first download so local & initial deployments serve real ZIP archives.
  const archiveBytes = buildSeedFallbackArchive(version)
  const computedHash = await sha256Hex(archiveBytes)
  await putPluginArchiveToR2(version.r2Key, archiveBytes, {
    pluginId: version.pluginId,
    version: version.version,
    sha256: computedHash,
  })

  return {
    body: archiveBytes,
    sha256: computedHash,
    sizeBytes: archiveBytes.byteLength,
    filename,
  }
}
