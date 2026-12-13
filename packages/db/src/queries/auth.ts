import { and, eq, gt, lt } from "drizzle-orm"

import type { AdmDatabase } from "../client.js"
import { oauthStates, sessions, type UserRow, users } from "../schema.js"

export interface GitHubUserProfile {
  githubId: string
  login: string
  name: string
  avatarUrl: string
  email: string | null
}

export async function hashSessionToken(rawToken: string): Promise<string> {
  const encoded = new TextEncoder().encode(rawToken)
  const digest = await crypto.subtle.digest("SHA-256", encoded)
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("")
}

export function generateSecureToken(byteLength = 32): string {
  const bytes = new Uint8Array(byteLength)
  crypto.getRandomValues(bytes)
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("")
}

export async function createOAuthState(db: AdmDatabase, returnTo: string, ttlSeconds = 600): Promise<string> {
  const state = generateSecureToken(24)
  const now = new Date()
  const expiresAt = new Date(now.getTime() + ttlSeconds * 1000).toISOString()

  await db.insert(oauthStates).values({
    state,
    returnTo: returnTo.startsWith("/") && !returnTo.startsWith("//") ? returnTo : "/submit",
    expiresAt,
    createdAt: now.toISOString(),
  })

  return state
}

export async function consumeOAuthState(db: AdmDatabase, state: string): Promise<{ returnTo: string } | null> {
  const nowIso = new Date().toISOString()
  const rows = await db
    .select()
    .from(oauthStates)
    .where(and(eq(oauthStates.state, state), gt(oauthStates.expiresAt, nowIso)))
    .limit(1)

  await db.delete(oauthStates).where(eq(oauthStates.state, state))
  const row = rows[0]
  if (!row) {
    return null
  }
  return { returnTo: row.returnTo }
}

export async function upsertGitHubUser(
  db: AdmDatabase,
  profile: GitHubUserProfile,
  adminLogins: string[] = [],
): Promise<UserRow> {
  const nowIso = new Date().toISOString()
  const normalizedAdmins = new Set(adminLogins.map((item) => item.trim().toLowerCase()).filter(Boolean))
  const shouldBeAdmin = normalizedAdmins.has(profile.login.toLowerCase())

  const existing = await db.select().from(users).where(eq(users.githubId, profile.githubId)).limit(1)

  const current = existing[0]
  if (current) {
    const nextRole = shouldBeAdmin ? "admin" : current.role
    await db
      .update(users)
      .set({
        login: profile.login,
        name: profile.name || profile.login,
        avatarUrl: profile.avatarUrl,
        email: profile.email,
        role: nextRole,
        updatedAt: nowIso,
      })
      .where(eq(users.id, current.id))

    return {
      ...current,
      login: profile.login,
      name: profile.name || profile.login,
      avatarUrl: profile.avatarUrl,
      email: profile.email,
      role: nextRole,
      updatedAt: nowIso,
    }
  }

  const created: UserRow = {
    id: crypto.randomUUID(),
    githubId: profile.githubId,
    login: profile.login,
    name: profile.name || profile.login,
    avatarUrl: profile.avatarUrl,
    email: profile.email,
    role: shouldBeAdmin ? "admin" : "developer",
    createdAt: nowIso,
    updatedAt: nowIso,
  }

  await db.insert(users).values(created)
  return created
}

export async function createUserSession(
  db: AdmDatabase,
  userId: string,
  ttlDays = 14,
): Promise<{ token: string; expiresAt: string }> {
  const token = generateSecureToken(32)
  const tokenHash = await hashSessionToken(token)
  const now = new Date()
  const expiresAt = new Date(now.getTime() + ttlDays * 24 * 60 * 60 * 1000).toISOString()

  await db.insert(sessions).values({
    tokenHash,
    userId,
    expiresAt,
    createdAt: now.toISOString(),
  })

  return { token, expiresAt }
}

export async function resolveSessionUser(
  db: AdmDatabase,
  rawToken: string | null | undefined,
): Promise<UserRow | null> {
  if (!rawToken) {
    return null
  }
  const tokenHash = await hashSessionToken(rawToken)
  const nowIso = new Date().toISOString()

  const rows = await db
    .select({
      user: users,
      expiresAt: sessions.expiresAt,
    })
    .from(sessions)
    .innerJoin(users, eq(sessions.userId, users.id))
    .where(and(eq(sessions.tokenHash, tokenHash), gt(sessions.expiresAt, nowIso)))
    .limit(1)

  return rows[0]?.user ?? null
}

export async function revokeUserSession(db: AdmDatabase, rawToken: string | null | undefined): Promise<void> {
  if (!rawToken) {
    return
  }
  const tokenHash = await hashSessionToken(rawToken)
  await db.delete(sessions).where(eq(sessions.tokenHash, tokenHash))
}

export async function pruneExpiredAuthRecords(db: AdmDatabase): Promise<void> {
  const nowIso = new Date().toISOString()
  await db.delete(sessions).where(lt(sessions.expiresAt, nowIso))
  await db.delete(oauthStates).where(lt(oauthStates.expiresAt, nowIso))
}
