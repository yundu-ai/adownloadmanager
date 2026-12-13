import { createFileRoute } from "@tanstack/react-router"

import { handleGitHubOAuthCallback } from "../../../../lib/server/auth"

export const Route = createFileRoute("/api/auth/github/callback")({
  server: {
    handlers: {
      GET: async ({ request }) => handleGitHubOAuthCallback(request),
    },
  },
})
