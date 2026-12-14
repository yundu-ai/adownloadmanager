import { MANIFEST_SCHEMA_URL } from "@adm/plugin-contract"

/**
 * Generates an in-memory demo plugin ZIP archive on demand.
 * `fflate` is dynamically imported only when the user clicks a demo generator button.
 */
export async function createSampleZipFile(sensitive: boolean): Promise<File> {
  const { strToU8, zipSync } = await import("fflate")
  const stamp = Math.floor(Date.now() / 1000) % 10000
  const version = `1.0.${stamp}`
  const manifest = sensitive
    ? {
        $schema: MANIFEST_SCHEMA_URL,
        schema_version: 1,
        id: "community.demo-resolver",
        name: "Community Media Resolver Demo",
        version,
        description: "Sample JS plugin declaring a scoped outbound network permission for review testing.",
        author: "Community Developer",
        runtime: "js",
        entry: "plugin.js",
        host_patterns: ["example.com", "*.example.com"],
        capabilities: ["capture", "resolve_url"],
        permissions: {
          network: { domains: ["api.example.com"] },
        },
      }
    : {
        $schema: MANIFEST_SCHEMA_URL,
        schema_version: 1,
        id: "community.demo-naming",
        name: "Community Smart Naming Demo",
        version,
        description: "Zero-permission declarative Capture Rule sample for instant auto-publish.",
        author: "Community Developer",
        runtime: "declarative",
        host_patterns: ["example.org"],
        capabilities: ["capture"],
        capture: {
          host_patterns: ["example.org"],
          fields: {
            title: [{ kind: "dom", scope: "document", selectors: ["h1"] }],
          },
        },
      }

  const entries: Record<string, Uint8Array> = {
    "manifest.json": strToU8(JSON.stringify(manifest, null, 2)),
  }
  if (sensitive) {
    entries["plugin.js"] = strToU8(
      "export function resolveUrl(req) { return { candidates: [], title: req?.page_title ?? null }; }\n",
    )
  }
  const archive = zipSync(entries)
  const copy = new Uint8Array(archive.byteLength)
  copy.set(archive)
  return new File([copy], `${manifest.id}-${version}.zip`, { type: "application/zip" })
}
