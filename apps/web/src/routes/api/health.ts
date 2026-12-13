import { createFileRoute } from "@tanstack/react-router"

import { getWorkerEnv, logError, logInfo } from "../../lib/server/runtime"

export const Route = createFileRoute("/api/health")({
  server: {
    handlers: {
      GET: async () => {
        const env = getWorkerEnv()
        try {
          const result = await env.DB.prepare("SELECT COUNT(*) as total FROM plugins").first<{
            total: number
          }>()
          logInfo("health_check", { ok: true, pluginCount: result?.total ?? 0 })
          return Response.json({
            ok: true,
            service: "adm-web",
            d1Connected: true,
            pluginCount: result?.total ?? 0,
            timestamp: new Date().toISOString(),
          })
        } catch (error) {
          logError("health_check_failed", error)
          return Response.json(
            {
              ok: false,
              service: "adm-web",
              d1Connected: false,
              error: "Database connectivity check failed. Run D1 migrations first.",
            },
            { status: 503 },
          )
        }
      },
    },
  },
})
