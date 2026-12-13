import { createFileRoute } from "@tanstack/react-router"

import { createUserSession, upsertGitHubUser } from "@adm/db"

import { buildSessionCookieHeader, isLocalhostUrl, toPublicUser } from "../../../lib/server/auth"
import { getDatabase, getWorkerSecrets, logInfo } from "../../../lib/server/runtime"

export const Route = createFileRoute("/api/auth/dev-login")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const secrets = getWorkerSecrets()
        if (!secrets.allowLocalDevAuth || !isLocalhostUrl(request.url)) {
          return Response.json({ error: "Local development sign-in is disabled in this environment." }, { status: 403 })
        }

        const db = getDatabase()
        const user = await upsertGitHubUser(
          db,
          {
            githubId: "local-dev-reviewer",
            login: "local-dev",
            name: "Local ADM Maintainer",
            avatarUrl: "/favicon.svg",
            email: "dev@localhost",
          },
          ["local-dev"],
        )
        const session = await createUserSession(db, user.id)

        logInfo("local_dev_login", { login: user.login, role: user.role })

        return Response.json(
          { user: toPublicUser(user) },
          {
            headers: {
              "Set-Cookie": buildSessionCookieHeader(session.token, request.url),
            },
          },
        )
      },
    },
  },
})
