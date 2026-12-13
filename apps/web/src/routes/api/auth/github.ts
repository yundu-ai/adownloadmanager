import { createFileRoute } from "@tanstack/react-router"

import { buildGitHubAuthorizeRedirect } from "../../../lib/server/auth"

export const Route = createFileRoute("/api/auth/github")({
  server: {
    handlers: {
      GET: async ({ request }) => {
        const url = new URL(request.url)
        const returnTo = url.searchParams.get("returnTo") || "/submit"
        return buildGitHubAuthorizeRedirect(request, returnTo)
      },
    },
  },
})
