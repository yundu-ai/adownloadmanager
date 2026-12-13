import { bindings, defineConfig } from "cf/config"

import { GITHUB_REPO_SLUG, SITE_ORIGIN } from "@adm/plugin-contract/site"

const PRODUCTION_DOMAIN = new URL(SITE_ORIGIN).host
const LOCAL_SITE_URL = "http://localhost:3000"

export default defineConfig(({ mode }) => {
  const isProd = mode === "production"

  return {
    worker: {
      name: "adownloadmanager",
      entrypoint: "@tanstack/react-start/server-entry",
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
          id: "f4b6effe-6740-48f8-93fa-1a8955acac8b",
        }),
        PLUGINS_BUCKET: bindings.r2({
          name: "adm-plugin-packages",
        }),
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
