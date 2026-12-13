import { createFileRoute } from "@tanstack/react-router"

import { submitPluginVersion } from "@adm/db"
import { inspectPluginArchive, MAX_PLUGIN_ARCHIVE_BYTES, PluginArchiveError } from "@adm/plugin-contract"

import { getSessionUserFromRequest } from "../../../../lib/server/auth"
import { getDatabase, logError, logInfo } from "../../../../lib/server/runtime"
import { buildPluginR2Key, putPluginArchiveToR2 } from "../../../../lib/server/storage"

export const Route = createFileRoute("/api/v1/plugins/upload")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const user = await getSessionUserFromRequest(request)
        if (!user) {
          return Response.json({ error: "Sign in with GitHub before uploading plugins." }, { status: 401 })
        }

        const contentLength = Number(request.headers.get("content-length") ?? "0")
        if (contentLength > MAX_PLUGIN_ARCHIVE_BYTES + 128 * 1024) {
          return Response.json({ error: "Uploaded archive exceeds the 10 MiB limit." }, { status: 413 })
        }

        let formData: FormData
        try {
          formData = await request.formData()
        } catch {
          return Response.json({ error: "Request must be multipart/form-data." }, { status: 400 })
        }

        const archiveField = formData.get("archive")
        if (!(archiveField instanceof File)) {
          return Response.json({ error: "Missing .zip file in field 'archive'." }, { status: 400 })
        }
        if (archiveField.size > MAX_PLUGIN_ARCHIVE_BYTES) {
          return Response.json({ error: "Uploaded archive exceeds the 10 MiB limit." }, { status: 413 })
        }

        const summary = String(formData.get("summary") ?? "").trim()
        const changelog = String(formData.get("changelog") ?? "").trim()
        const repositoryUrlRaw = String(formData.get("repositoryUrl") ?? "").trim()
        const repositoryUrl =
          repositoryUrlRaw.startsWith("https://") || repositoryUrlRaw.startsWith("http://") ? repositoryUrlRaw : null

        try {
          const bytes = new Uint8Array(await archiveField.arrayBuffer())
          const inspection = await inspectPluginArchive(bytes)
          const r2Key = buildPluginR2Key(inspection.manifest.id, inspection.manifest.version)

          await putPluginArchiveToR2(r2Key, bytes, {
            pluginId: inspection.manifest.id,
            version: inspection.manifest.version,
            sha256: inspection.sha256,
          })

          const db = getDatabase()
          const result = await submitPluginVersion(db, {
            uploader: user,
            manifest: inspection.manifest,
            manifestRaw: inspection.manifestRaw,
            summary,
            changelog,
            repositoryUrl,
            r2Key,
            sha256: inspection.sha256,
            archiveSizeBytes: inspection.sizeBytes,
          })

          logInfo("plugin_version_uploaded", {
            pluginId: result.pluginId,
            version: result.version,
            uploader: user.login,
            reviewStatus: result.reviewStatus,
            riskLevel: result.riskReport.riskLevel,
          })

          return Response.json(
            {
              ok: true,
              pluginId: result.pluginId,
              version: result.version,
              reviewStatus: result.reviewStatus,
              riskReport: result.riskReport,
              sha256: inspection.sha256,
              fileCount: inspection.filePaths.length,
            },
            { status: 201 },
          )
        } catch (error) {
          if (error instanceof PluginArchiveError) {
            return Response.json(
              {
                error: error.message,
                code: error.code,
                issues: error.details ?? [],
              },
              { status: 422 },
            )
          }

          logError("plugin_upload_failed", error, { uploader: user.login })
          return Response.json(
            {
              error: error instanceof Error ? error.message : "Failed to publish plugin.",
            },
            { status: 400 },
          )
        }
      },
    },
  },
})
