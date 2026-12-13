#!/usr/bin/env node
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs"
import { dirname, resolve } from "node:path"
import { fileURLToPath } from "node:url"

import { SCHEMA_BASE_URL } from "../src/site.ts"

const scriptDir = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(scriptDir, "../../..")
const sourceDir = resolve(repoRoot, "schemas/plugin")
const outputFile = resolve(scriptDir, "../src/generated/schemas.ts")
const checkOnly = process.argv.includes("--check")

const schemaFiles = readdirSync(sourceDir)
  .filter((name) => name.endsWith(".schema.json"))
  .toSorted()

// The schema `$id` origin is derived from SITE_ORIGIN (src/site.ts) so moving the
// hub to a new domain only needs one edit plus `pnpm run schemas:sync`.
const idPattern = /("\$id"\s*:\s*)"[^"]*"/
const driftedFiles = []

function expectedIdFor(fileName) {
  return `${SCHEMA_BASE_URL}/${fileName}`
}

for (const fileName of schemaFiles) {
  const filePath = resolve(sourceDir, fileName)
  const raw = readFileSync(filePath, "utf8")
  if (!idPattern.test(raw)) {
    console.error(`Schema ${fileName} has no top-level "$id" and cannot be derived from SITE_ORIGIN.`)
    process.exit(1)
  }
  const normalized = raw.replace(idPattern, `$1"${expectedIdFor(fileName)}"`)
  if (normalized === raw) {
    continue
  }
  driftedFiles.push(fileName)
  if (!checkOnly) {
    writeFileSync(filePath, normalized, "utf8")
  }
}

if (checkOnly && driftedFiles.length > 0) {
  console.error(`Schema $id is out of sync with SITE_ORIGIN for: ${driftedFiles.join(", ")}`)
  console.error("Run `pnpm run schemas:sync` and commit the updated schemas.")
  process.exit(1)
}
if (driftedFiles.length > 0) {
  console.log(`Rewrote $id from SITE_ORIGIN (${SCHEMA_BASE_URL}) in ${driftedFiles.length} schema file(s).`)
}

const entries = schemaFiles.map((fileName) => {
  const raw = readFileSync(resolve(sourceDir, fileName), "utf8")
  const parsed = JSON.parse(raw)
  return [fileName, parsed]
})

const serializedEntries = entries
  .map(([fileName, parsed]) => `  ${JSON.stringify(fileName)}: ${JSON.stringify(parsed, null, 2)}`)
  .join(",\n")

const content = `// AUTO-GENERATED from /schemas/plugin/*.schema.json — DO NOT EDIT MANUALLY.
// Run \`pnpm run schemas:sync\` after changing root schemas/plugin/ files.

export const PLUGIN_SCHEMA_NAMES = ${JSON.stringify(schemaFiles, null, 2)} as const;

export type PluginSchemaName = (typeof PLUGIN_SCHEMA_NAMES)[number];

export const PLUGIN_SCHEMAS: Record<PluginSchemaName, Record<string, unknown>> = {
${serializedEntries}
};

export const MANIFEST_SCHEMA = PLUGIN_SCHEMAS["manifest.schema.json"];
`

if (checkOnly) {
  let existing = ""
  try {
    existing = readFileSync(outputFile, "utf8")
  } catch {
    console.error(`Missing generated schema file: ${outputFile}`)
    console.error("Run `pnpm run schemas:sync` to generate it.")
    process.exit(1)
  }
  if (existing !== content) {
    console.error("Generated plugin schemas are out of sync with /schemas/plugin/*.schema.json.")
    console.error("Run `pnpm run schemas:sync` and commit the updated file.")
    process.exit(1)
  }
  console.log(`Plugin schemas verified (${schemaFiles.length} files in sync).`)
  process.exit(0)
}

mkdirSync(dirname(outputFile), { recursive: true })
writeFileSync(outputFile, content, "utf8")
console.log(`Synced ${schemaFiles.length} plugin schemas into src/generated/schemas.ts.`)
