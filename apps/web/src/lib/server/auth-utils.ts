import type { UserRow } from "@adm/db"

export const SESSION_COOKIE_NAME = "adm_hub_session"
const SESSION_TTL_SECONDS = 14 * 24 * 60 * 60

export interface PublicUser {
  id: string
  login: string
  name: string
  avatarUrl: string
  role: "developer" | "reviewer" | "admin"
}

export function toPublicUser(user: UserRow): PublicUser {
  return {
    id: user.id,
    login: user.login,
    name: user.name,
    avatarUrl: user.avatarUrl,
    role: user.role,
  }
}

export function parseCookieValue(cookieHeader: string | null, name: string): string | null {
  if (!cookieHeader) {
    return null
  }
  const parts = cookieHeader.split(";")
  for (const part of parts) {
    const idx = part.indexOf("=")
    if (idx === -1) {
      continue
    }
    const key = part.slice(0, idx).trim()
    if (key === name) {
      return decodeURIComponent(part.slice(idx + 1).trim())
    }
  }
  return null
}

export function buildSessionCookieHeader(token: string, requestUrl: string): string {
  const isSecure = requestUrl.startsWith("https://")
  const attributes = [
    `${SESSION_COOKIE_NAME}=${encodeURIComponent(token)}`,
    "Path=/",
    "HttpOnly",
    "SameSite=Lax",
    `Max-Age=${SESSION_TTL_SECONDS}`,
  ]
  if (isSecure) {
    attributes.push("Secure")
  }
  return attributes.join("; ")
}

export function buildClearSessionCookieHeader(requestUrl: string): string {
  const isSecure = requestUrl.startsWith("https://")
  const attributes = [`${SESSION_COOKIE_NAME}=`, "Path=/", "HttpOnly", "SameSite=Lax", "Max-Age=0"]
  if (isSecure) {
    attributes.push("Secure")
  }
  return attributes.join("; ")
}

export function isLocalhostUrl(urlString: string): boolean {
  try {
    const parsed = new URL(urlString)
    return parsed.hostname === "localhost" || parsed.hostname === "127.0.0.1"
  } catch {
    return false
  }
}
