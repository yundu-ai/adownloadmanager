import { createFileRoute } from "@tanstack/react-router"

import {
  getSessionUserFromRequest,
  isGitHubOAuthConfigured,
  isLocalhostUrl,
  toPublicUser,
} from "../../../lib/server/auth"
import { getWorkerSecrets } from "../../../lib/server/runtime"

export const Route = createFileRoute("/api/auth/me")({
  server: {
    handlers: {
      GET: async ({ request }) => {
        const user = await getSessionUserFromRequest(request)
        const secrets = getWorkerSecrets()
        return Response.json({
          user: user ? toPublicUser(user) : null,
          oauthConfigured: isGitHubOAuthConfigured(),
          localDevAuthAvailable: secrets.allowLocalDevAuth && isLocalhostUrl(request.url),
        })
      },
    },
  },
})
