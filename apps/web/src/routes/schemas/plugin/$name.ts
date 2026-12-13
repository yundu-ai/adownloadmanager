import { createFileRoute } from "@tanstack/react-router"

import { PLUGIN_SCHEMAS, type PluginSchemaName } from "@adm/plugin-contract"

export const Route = createFileRoute("/schemas/plugin/$name")({
  server: {
    handlers: {
      GET: async ({ params }) => {
        const schema = PLUGIN_SCHEMAS[params.name as PluginSchemaName]
        if (!schema) {
          return Response.json(
            {
              error: "Schema not found",
              available: Object.keys(PLUGIN_SCHEMAS),
            },
            { status: 404 },
          )
        }

        return new Response(JSON.stringify(schema, null, 2), {
          status: 200,
          headers: {
            "Content-Type": "application/schema+json; charset=utf-8",
            "Cache-Control": "public, max-age=3600",
            "Access-Control-Allow-Origin": "*",
          },
        })
      },
    },
  },
})
