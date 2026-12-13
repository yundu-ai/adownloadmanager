import { createFileRoute } from "@tanstack/react-router"

import { signOutRequest } from "../../../lib/server/auth"

export const Route = createFileRoute("/api/auth/logout")({
  server: {
    handlers: {
      POST: async ({ request }) => signOutRequest(request),
    },
  },
})
