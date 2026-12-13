import { createFileRoute } from "@tanstack/react-router"

import { getPluginDetail } from "@adm/db"

import { getDatabase } from "../../../../../lib/server/runtime"

export const Route = createFileRoute("/api/v1/plugins/$pluginId/")({
  server: {
    handlers: {
      GET: async ({ params, request }) => {
        const url = new URL(request.url)
        const db = getDatabase()
        const detail = await getPluginDetail(db, params.pluginId, url.origin)
        if (!detail || detail.plugin.status !== "published") {
          return Response.json({ error: "Plugin not found" }, { status: 404 })
        }
        return Response.json(detail, {
          headers: {
            "Cache-Control": "public, max-age=60",
            "Access-Control-Allow-Origin": "*",
          },
        })
      },
    },
  },
})
