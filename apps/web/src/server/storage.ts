import { strToU8, zipSync } from "fflate"

import douyinPluginTs from "../../../../plugins/builtin/douyin/plugin.ts?raw"
import facebookPluginJs from "../../../../plugins/official/facebook-capture/plugin.js?raw"
import instagramPluginJs from "../../../../plugins/official/instagram-capture/plugin.js?raw"
import rednotePluginJs from "../../../../plugins/official/rednote-capture/plugin.js?raw"
import subtitleProvidersPluginJs from "../../../../plugins/official/subtitle-providers/plugin.js?raw"
import telegramPluginJs from "../../../../plugins/official/telegram-capture/plugin.js?raw"
import wasmTaggerCargoToml from "../../../../plugins/official/wasm-media-tagger/Cargo.toml?raw"
import wasmTaggerLibRs from "../../../../plugins/official/wasm-media-tagger/src/lib.rs?raw"
import wasmTaggerWit from "../../../../plugins/official/wasm-media-tagger/wit/world.wit?raw"
import xTwitterPluginJs from "../../../../plugins/official/x-twitter-capture/plugin.js?raw"
import youtubePluginJs from "../../../../plugins/official/youtube-chapters/plugin.js?raw"
import ytdlpExecutorPluginJs from "../../../../plugins/official/ytdlp-executor/plugin.js?raw"

const REAL_SEED_ENTRIES: Record<string, Record<string, string>> = {
  "builtin.douyin": { "plugin.ts": douyinPluginTs },
  "official.youtube-chapters": { "plugin.js": youtubePluginJs },
  "official.instagram-capture": { "plugin.js": instagramPluginJs },
  "official.x-twitter-capture": { "plugin.js": xTwitterPluginJs },
  "official.facebook-capture": { "plugin.js": facebookPluginJs },
  "official.rednote-capture": { "plugin.js": rednotePluginJs },
  "official.telegram-capture": { "plugin.js": telegramPluginJs },
  "official.ytdlp-executor": { "plugin.js": ytdlpExecutorPluginJs },
  "official.subtitle-providers": { "plugin.js": subtitleProvidersPluginJs },
  "official.wasm-media-tagger": {
    "Cargo.toml": wasmTaggerCargoToml,
    "src/lib.rs": wasmTaggerLibRs,
    "wit/world.wit": wasmTaggerWit,
  },
}

import { getPluginArchiveFromD1, type PluginVersionRow, putPluginArchiveToD1 } from "@adm/db"
import { sha256Hex } from "@adm/plugin-contract"

import { getDatabase, getPluginsBucket } from "./runtime"

export function buildPluginArchiveKey(pluginId: string, version: string): string {
  return `plugins/${pluginId}/${version}/${pluginId}-${version}.zip`
}

/**
 * Stores a plugin `.zip` archive in R2 when `PLUGINS_BUCKET` is bound, or in D1
 * (`plugin_archive_chunks`) by default so the hub runs without requiring R2.
 */
export async function putPluginArchive(
  archiveKey: string,
  bytes: Uint8Array,
  metadata: { pluginId: string; version: string; sha256: string },
): Promise<void> {
  const bucket = getPluginsBucket()
  if (bucket) {
    await bucket.put(archiveKey, bytes, {
      httpMetadata: {
        contentType: "application/zip",
      },
      customMetadata: {
        pluginId: metadata.pluginId,
        version: metadata.version,
        sha256: metadata.sha256,
      },
    })
    return
  }

  await putPluginArchiveToD1(getDatabase(), archiveKey, bytes, metadata.sha256)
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

  const realFiles = REAL_SEED_ENTRIES[version.pluginId]
  if (realFiles) {
    for (const [name, content] of Object.entries(realFiles)) {
      files[name] = strToU8(content)
    }
  } else {
    try {
      const parsed = JSON.parse(version.manifestJson) as {
        runtime?: string
        entry?: string
      }
      if (parsed.entry && (parsed.runtime === "js" || parsed.runtime === "ts")) {
        files[parsed.entry] = strToU8(
          `// Reference entry for ${version.pluginId} v${version.version}\nexport function on_capture_enrich(req) {\n  return null;\n}\n`,
        )
      }
    } catch {
      // Keep manifest + README if manifest JSON is not parseable
    }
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
  const filename = `${version.pluginId}-${version.version}.zip`
  const bucket = getPluginsBucket()

  if (bucket) {
    const existingR2 = await bucket.get(version.r2Key)
    if (existingR2) {
      return {
        body: existingR2.body,
        sha256: existingR2.customMetadata?.sha256 || version.sha256,
        sizeBytes: existingR2.size,
        filename,
      }
    }
  }

  // Always check D1 as primary store (when R2 is disabled) and fallback store
  // (for packages uploaded before R2 is enabled later).
  const existingD1 = await getPluginArchiveFromD1(getDatabase(), version.r2Key)
  if (existingD1) {
    return {
      body: existingD1.bytes,
      sha256: existingD1.sha256 || version.sha256,
      sizeBytes: existingD1.sizeBytes,
      filename,
    }
  }

  // Materialize seed packages on first download so local & initial deployments serve real ZIP archives.
  const archiveBytes = buildSeedFallbackArchive(version)
  const computedHash = await sha256Hex(archiveBytes)
  await putPluginArchive(version.r2Key, archiveBytes, {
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
