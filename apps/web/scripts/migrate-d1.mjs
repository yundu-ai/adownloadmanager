// Resolves the D1 database ID from cloudflare.config.ts so migration commands
// keep cloudflare.config.ts as the single source of truth for bindings.
import { spawnSync } from "node:child_process"
import { createRequire } from "node:module"
import path from "node:path"
import { fileURLToPath } from "node:url"

const appDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
const local = process.argv.includes("--local")
const mode = local ? "development" : "production"

const configModule = await import(path.join(appDir, "cloudflare.config.ts"))
const configExport = configModule.default
const config = typeof configExport === "function" ? await configExport({ mode, isPreview: false }) : await configExport
const databaseId = config?.worker?.env?.DB?.id

if (typeof databaseId !== "string" || databaseId.length === 0) {
  console.error("cloudflare.config.ts does not declare a D1 binding `DB` with an `id`.")
  process.exit(1)
}

const require = createRequire(import.meta.url)
const cfBin = path.join(path.dirname(require.resolve("cf/package.json")), "bin/cf")
const args = [
  cfBin,
  "d1",
  "migrations",
  "apply",
  databaseId,
  "--dir",
  path.join(appDir, "../../packages/db/migrations"),
]
if (local) args.push("--local")

const result = spawnSync(process.execPath, args, { cwd: appDir, stdio: "inherit" })
process.exit(result.status ?? 1)
