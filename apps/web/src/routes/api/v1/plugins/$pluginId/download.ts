import { createFileRoute } from "@tanstack/react-router"

import { getDownloadableVersion, recordPluginDownload } from "@adm/db"

import { getDatabase, logInfo } from "../../../../../lib/server/runtime"
import { getOrMaterializePluginArchive } from "../../../../../lib/server/storage"

export const Route = createFileRoute("/api/v1/plugins/$pluginId/download")({
  server: {
    handlers: {
      GET: async ({ params, request }) => {
        const url = new URL(request.url)
        const requestedVersion = url.searchParams.get("version") ?? undefined
        const db = getDatabase()
        const match = await getDownloadableVersion(db, params.pluginId, requestedVersion)

        if (!match) {
          return Response.json({ error: "Plugin package not found or not published." }, { status: 404 })
        }

        const archive = await getOrMaterializePluginArchive(match.version)
        await recordPluginDownload(db, match.plugin.id, match.version.id)

        logInfo("plugin_downloaded", {
          pluginId: match.plugin.id,
          version: match.version.version,
          sizeBytes: archive.sizeBytes,
        })

        return new Response(archive.body, {
          status: 200,
          headers: {
            "Content-Type": "application/zip",
            "Content-Disposition": `attachment; filename="${archive.filename}"`,
            "Content-Length": String(archive.sizeBytes),
            "X-Plugin-ID": match.plugin.id,
            "X-Plugin-Version": match.version.version,
            "X-Plugin-SHA256": archive.sha256,
            "Cache-Control": "public, max-age=300",
          },
        })
      },
    },
  },
})
