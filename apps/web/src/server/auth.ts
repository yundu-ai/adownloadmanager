import {
  consumeOAuthState,
  createOAuthState,
  createUserSession,
  type GitHubUserProfile,
  resolveSessionUser,
  revokeUserSession,
  upsertGitHubUser,
  type UserRow,
} from "@adm/db"

import {
  buildClearSessionCookieHeader,
  buildSessionCookieHeader,
  isLocalhostUrl,
  parseCookieValue,
  type PublicUser,
  SESSION_COOKIE_NAME,
  toPublicUser,
} from "./auth-utils"
import { getAdminLogins, getDatabase, getWorkerEnv, getWorkerSecrets } from "./runtime"

export {
  buildClearSessionCookieHeader,
  buildSessionCookieHeader,
  isLocalhostUrl,
  parseCookieValue,
  type PublicUser,
  SESSION_COOKIE_NAME,
  toPublicUser,
}

export function isGitHubOAuthConfigured(): boolean {
  const { githubClientId, githubClientSecret } = getWorkerSecrets()
  return Boolean(
    githubClientId &&
    githubClientSecret &&
    !githubClientId.startsWith("replace-with-") &&
    !githubClientSecret.startsWith("replace-with-"),
  )
}

export async function getSessionUserFromRequest(request: Request): Promise<UserRow | null> {
  const token = parseCookieValue(request.headers.get("cookie"), SESSION_COOKIE_NAME)
  if (!token) {
    return null
  }
  const db = getDatabase()
  return resolveSessionUser(db, token)
}

export async function buildGitHubAuthorizeRedirect(request: Request, returnTo: string): Promise<Response> {
  const { githubClientId } = getWorkerSecrets()
  if (!isGitHubOAuthConfigured() || !githubClientId) {
    const fallbackUrl = new URL("/submit", request.url)
    fallbackUrl.searchParams.set("auth_error", "github_oauth_not_configured")
    return Response.redirect(fallbackUrl.toString(), 302)
  }

  const db = getDatabase()
  const state = await createOAuthState(db, returnTo)
  const env = getWorkerEnv()
  const baseUrl = env.SITE_URL || new URL(request.url).origin
  const callbackUrl = new URL("/api/auth/github/callback", baseUrl).toString()

  const authorizeUrl = new URL("https://github.com/login/oauth/authorize")
  authorizeUrl.searchParams.set("client_id", githubClientId)
  authorizeUrl.searchParams.set("redirect_uri", callbackUrl)
  authorizeUrl.searchParams.set("scope", "read:user user:email")
  authorizeUrl.searchParams.set("state", state)

  return Response.redirect(authorizeUrl.toString(), 302)
}

interface GitHubTokenResponse {
  access_token?: string
  error?: string
  error_description?: string
}

interface GitHubApiUser {
  id: number
  login: string
  name: string | null
  avatar_url: string
  email: string | null
}

export async function handleGitHubOAuthCallback(request: Request): Promise<Response> {
  const url = new URL(request.url)
  const code = url.searchParams.get("code")
  const state = url.searchParams.get("state")

  if (!code || !state) {
    const failUrl = new URL("/submit?auth_error=missing_oauth_params", request.url)
    return Response.redirect(failUrl.toString(), 302)
  }

  const db = getDatabase()
  const consumed = await consumeOAuthState(db, state)
  if (!consumed) {
    const failUrl = new URL("/submit?auth_error=invalid_oauth_state", request.url)
    return Response.redirect(failUrl.toString(), 302)
  }

  const { githubClientId, githubClientSecret } = getWorkerSecrets()
  if (!githubClientId || !githubClientSecret) {
    const failUrl = new URL("/submit?auth_error=github_oauth_not_configured", request.url)
    return Response.redirect(failUrl.toString(), 302)
  }

  const env = getWorkerEnv()
  const baseUrl = env.SITE_URL || url.origin
  const callbackUrl = new URL("/api/auth/github/callback", baseUrl).toString()

  const tokenResp = await fetch("https://github.com/login/oauth/access_token", {
    method: "POST",
    headers: {
      Accept: "application/json",
      "Content-Type": "application/json",
      "User-Agent": "ADM-Plugin-Hub/1.0",
    },
    body: JSON.stringify({
      client_id: githubClientId,
      client_secret: githubClientSecret,
      code,
      redirect_uri: callbackUrl,
    }),
  })

  if (!tokenResp.ok) {
    const failUrl = new URL("/submit?auth_error=token_exchange_failed", request.url)
    return Response.redirect(failUrl.toString(), 302)
  }

  const tokenData = (await tokenResp.json()) as GitHubTokenResponse
  if (!tokenData.access_token) {
    const failUrl = new URL("/submit?auth_error=missing_access_token", request.url)
    return Response.redirect(failUrl.toString(), 302)
  }

  const userResp = await fetch("https://api.github.com/user", {
    headers: {
      Accept: "application/vnd.github+json",
      Authorization: `Bearer ${tokenData.access_token}`,
      "User-Agent": "ADM-Plugin-Hub/1.0",
    },
  })

  if (!userResp.ok) {
    const failUrl = new URL("/submit?auth_error=github_user_fetch_failed", request.url)
    return Response.redirect(failUrl.toString(), 302)
  }

  const ghUser = (await userResp.json()) as GitHubApiUser
  const profile: GitHubUserProfile = {
    githubId: String(ghUser.id),
    login: ghUser.login,
    name: ghUser.name || ghUser.login,
    avatarUrl: ghUser.avatar_url,
    email: ghUser.email,
  }

  const user = await upsertGitHubUser(db, profile, getAdminLogins())
  const session = await createUserSession(db, user.id)

  const redirectTarget = new URL(consumed.returnTo, request.url)
  return new Response(null, {
    status: 302,
    headers: {
      Location: redirectTarget.toString(),
      "Set-Cookie": buildSessionCookieHeader(session.token, request.url),
    },
  })
}

export async function signOutRequest(request: Request): Promise<Response> {
  const token = parseCookieValue(request.headers.get("cookie"), SESSION_COOKIE_NAME)
  if (token) {
    const db = getDatabase()
    await revokeUserSession(db, token)
  }
  return Response.json(
    { ok: true },
    {
      headers: {
        "Set-Cookie": buildClearSessionCookieHeader(request.url),
      },
    },
  )
}
