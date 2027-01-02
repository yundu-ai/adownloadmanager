import { createFileRoute, useNavigate } from "@tanstack/react-router"
import { useCallback } from "react"
import { z } from "zod"

import { ensureI18nNamespaces } from "@/lib/i18n"
import { PluginHubPage } from "@/pages/plugins/page"
import { HubPendingView } from "@/pages/plugins/pending-view"
import { listPluginsFn } from "@/server/fns"

const pluginSearchSchema = z.object({
  q: z.string().optional().catch(undefined),
  runtime: z.enum(["declarative", "js", "ts", "wasm", "sidecar"]).optional().catch(undefined),
  capability: z
    .enum(["capture", "resolve_url", "download_hooks", "transfer_executor", "subtitle_provider", "publish", "ui"])
    .optional()
    .catch(undefined),
  risk: z.enum(["safe", "review_required"]).optional().catch(undefined),
  sort: z.enum(["downloads", "updated", "name"]).optional().catch(undefined),
})

export type PluginSearchParams = z.infer<typeof pluginSearchSchema>

export const Route = createFileRoute("/plugins/")({
  validateSearch: (search) => pluginSearchSchema.parse(search),
  loaderDeps: ({ search }) => search,
  loader: async ({ deps, context }) => {
    const [plugins] = await Promise.all([
      listPluginsFn({ data: deps }),
      ensureI18nNamespaces(context.i18n, context.locale, ["plugins"]),
    ])
    return { plugins }
  },
  head: () => ({
    meta: [
      { title: "ADM Plugin Hub — Verified Declarative, JS/TS & Wasm Plugins" },
      {
        name: "description",
        content:
          "Browse ADM plugins validated against JSON Schema Draft 2020-12 with explicit permission declarations and SHA-256 checksums.",
      },
    ],
  }),
  pendingComponent: HubPendingView,
  component: PluginHubRoute,
})

function PluginHubRoute() {
  const { plugins } = Route.useLoaderData()
  const search = Route.useSearch()
  const navigate = useNavigate({ from: Route.fullPath })

  const handleUpdateSearch = useCallback(
    (patch: Partial<PluginSearchParams>) => {
      void navigate({
        search: (prev) => {
          const next: PluginSearchParams = { ...prev, ...patch }
          if (!next.q) {
            delete next.q
          }
          if (!next.runtime) {
            delete next.runtime
          }
          if (!next.capability) {
            delete next.capability
          }
          if (!next.risk) {
            delete next.risk
          }
          if (!next.sort || next.sort === "downloads") {
            delete next.sort
          }
          return next
        },
      })
    },
    [navigate],
  )

  const handleResetFilters = useCallback(() => {
    void navigate({ search: {} })
  }, [navigate])

  return (
    <PluginHubPage
      plugins={plugins}
      search={search}
      onUpdateSearch={handleUpdateSearch}
      onResetFilters={handleResetFilters}
    />
  )
}
