import { readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"

import { bindings, defineConfig } from "cf/config"

// Read SITE_ORIGIN and GITHUB_REPO_SLUG from @adm/plugin-contract without a static ESM import:
// @cloudflare/vite-plugin adds all static config module dependencies to Vite's `server.fs.deny`,
// which blocks runtime SSR imports of `@adm/plugin-contract` during `vite dev`.
function readSiteConstants(): { siteOrigin: string; githubRepoSlug: string } {
  const sitePath = fileURLToPath(new URL("../../packages/plugin-contract/src/site.ts", import.meta.url))
  const source = readFileSync(sitePath, "utf8")
  const siteOrigin = /export const SITE_ORIGIN = "([^"]+)"/.exec(source)?.[1]
  const githubRepoSlug = /export const GITHUB_REPO_SLUG = "([^"]+)"/.exec(source)?.[1]
  if (!siteOrigin || !githubRepoSlug) {
    throw new Error("Failed to read SITE_ORIGIN / GITHUB_REPO_SLUG from packages/plugin-contract/src/site.ts")
  }
  return { siteOrigin, githubRepoSlug }
}

const { siteOrigin: SITE_ORIGIN, githubRepoSlug: GITHUB_REPO_SLUG } = readSiteConstants()
const PRODUCTION_DOMAIN = new URL(SITE_ORIGIN).host
const LOCAL_SITE_URL = "http://localhost:3000"

export default defineConfig(({ mode }) => {
  const isProd = mode === "production"

  return {
    worker: {
      name: "adownloadmanager",
      entrypoint: "./src/worker.ts",
      compatibilityDate: "2026-12-08",
      compatibilityFlags: ["nodejs_compat"],
      // Custom domain binding; `cf deploy` provisions the DNS record and certificate.
      domains: isProd ? [PRODUCTION_DOMAIN] : undefined,
      observability: {
        enabled: true,
        logs: {
          enabled: true,
          headSamplingRate: 1,
        },
        traces: {
          enabled: true,
          headSamplingRate: 0.05,
        },
      },
      env: {
        DB: bindings.d1({
          name: "adm-plugin-hub",
          id: "8fff1f50-f810-4c15-9161-4a8fa1ce1888",
        }),
        // Plugin .zip archives are stored in D1 (`plugin_archive_chunks`) by default.
        // When R2 is enabled later, uncomment `PLUGINS_BUCKET` below — new uploads will
        // go to R2 automatically while existing D1 archives continue to serve as fallback:
        // PLUGINS_BUCKET: bindings.r2({ name: "adm-plugin-packages" }),
        // Production OAuth redirects must target the public domain, never localhost.
        SITE_URL: bindings.text(process.env.SITE_URL ?? (isProd ? SITE_ORIGIN : LOCAL_SITE_URL)),
        GITHUB_REPO: bindings.text(process.env.GITHUB_REPO ?? GITHUB_REPO_SLUG),
        ADMIN_GITHUB_LOGINS: bindings.text(process.env.ADMIN_GITHUB_LOGINS ?? ""),
        // OAuth secrets are managed out-of-band with `cf workers secrets update`
        // (see README): they are not declared here so deploys never require them,
        // and existing secrets survive redeploys. Local dev injects `.dev.vars`.
        GITHUB_CLIENT_ID: isProd ? undefined : bindings.text(process.env.GITHUB_CLIENT_ID ?? ""),
        GITHUB_CLIENT_SECRET: isProd ? undefined : bindings.text(process.env.GITHUB_CLIENT_SECRET ?? ""),
        ALLOW_LOCAL_DEV_AUTH: isProd ? false : bindings.text(process.env.ALLOW_LOCAL_DEV_AUTH ?? "false"),
      },
    },
  }
})
