import { bindings, defineConfig } from "cf/config"

export default defineConfig(({ mode }) => {
  const isProd = mode === "production"

  return {
    worker: {
      name: "adownloadmanager",
      entrypoint: "@tanstack/react-start/server-entry",
      compatibilityDate: "2026-12-08",
      compatibilityFlags: ["nodejs_compat"],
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
          id: "00000000-0000-0000-0000-000000000000",
        }),
        PLUGINS_BUCKET: bindings.r2({
          name: "adm-plugin-packages",
        }),
        SITE_URL: bindings.text(process.env.SITE_URL ?? "http://localhost:3000"),
        GITHUB_REPO: bindings.text(process.env.GITHUB_REPO ?? "adm-project/adownloadmanager"),
        ADMIN_GITHUB_LOGINS: bindings.text(process.env.ADMIN_GITHUB_LOGINS ?? ""),
        GITHUB_CLIENT_ID: isProd ? bindings.secret() : bindings.text(process.env.GITHUB_CLIENT_ID ?? ""),
        GITHUB_CLIENT_SECRET: isProd ? bindings.secret() : bindings.text(process.env.GITHUB_CLIENT_SECRET ?? ""),
        ALLOW_LOCAL_DEV_AUTH: isProd ? false : bindings.text(process.env.ALLOW_LOCAL_DEV_AUTH ?? "false"),
      },
    },
  }
})
