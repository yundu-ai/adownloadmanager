import { createFileRoute } from "@tanstack/react-router"

import { buildRegistryIndex, type PluginListFilter } from "@adm/db"
import type { PluginCapability, PluginRiskLevel, PluginRuntime } from "@adm/plugin-contract"

import { getDatabase } from "../../../lib/server/runtime"

const VALID_RUNTIMES = new Set<PluginRuntime>(["declarative", "js", "ts", "wasm"])
const VALID_CAPABILITIES = new Set<PluginCapability>(["capture", "resolve_url", "download_hooks", "publish", "ui"])
const VALID_RISKS = new Set<PluginRiskLevel>(["safe", "review_required"])

export const Route = createFileRoute("/api/v1/registry.json")({
  server: {
    handlers: {
      GET: async ({ request }) => {
        const url = new URL(request.url)
        const runtimeParam = url.searchParams.get("runtime") as PluginRuntime | null
        const capParam = url.searchParams.get("capability") as PluginCapability | null
        const riskParam = url.searchParams.get("risk") as PluginRiskLevel | null
        const sortParam = url.searchParams.get("sort")

        const filter: PluginListFilter = {
          q: url.searchParams.get("q") ?? undefined,
          runtime: runtimeParam && VALID_RUNTIMES.has(runtimeParam) ? runtimeParam : undefined,
          capability: capParam && VALID_CAPABILITIES.has(capParam) ? capParam : undefined,
          risk: riskParam && VALID_RISKS.has(riskParam) ? riskParam : undefined,
          sort: sortParam === "downloads" || sortParam === "updated" || sortParam === "name" ? sortParam : "downloads",
        }

        const db = getDatabase()
        const payload = await buildRegistryIndex(db, filter, url.origin)

        return Response.json(payload, {
          headers: {
            "Cache-Control": "public, max-age=60",
            "Access-Control-Allow-Origin": "*",
          },
        })
      },
    },
  },
})
