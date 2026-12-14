import { createServerFn } from "@tanstack/react-start"
import { getRequest } from "@tanstack/react-start/server"
import { z } from "zod"

import {
  getPluginDetail,
  listPendingReviewVersions,
  listPlugins,
  listUserSubmittedPlugins,
  type PendingReviewItem,
  type PluginDetailView,
  type PluginListFilter,
  reviewPluginVersion,
} from "@adm/db"
import type { RegistryPluginSummary } from "@adm/plugin-contract"

import {
  getSessionUserFromRequest,
  isGitHubOAuthConfigured,
  isLocalhostUrl,
  type PublicUser,
  toPublicUser,
} from "./auth"
import { fetchLatestRelease, type ReleaseSummary } from "./releases"
import { getDatabase, getWorkerSecrets } from "./runtime"

const pluginListInputSchema = z.object({
  q: z.string().max(120).optional(),
  runtime: z.enum(["declarative", "js", "ts", "wasm"]).optional(),
  capability: z.enum(["capture", "resolve_url", "download_hooks", "publish", "ui"]).optional(),
  risk: z.enum(["safe", "review_required"]).optional(),
  sort: z.enum(["downloads", "updated", "name"]).optional(),
  limit: z.number().int().min(1).max(100).optional(),
})

const pluginIdInputSchema = z.object({
  pluginId: z.string().min(3).max(128),
})

const reviewInputSchema = z.object({
  versionId: z.string().min(1),
  decision: z.enum(["approved", "rejected"]),
  notes: z.string().max(500).optional(),
})

export interface AuthContextPayload {
  user: PublicUser | null
  oauthConfigured: boolean
  localDevAuthAvailable: boolean
}

export interface DeveloperDashboardPayload {
  auth: AuthContextPayload
  myPlugins: RegistryPluginSummary[]
  pendingReviews: PendingReviewItem[]
}

export const getAuthContextFn = createServerFn({ method: "GET" }).handler(async (): Promise<AuthContextPayload> => {
  const request = getRequest()
  const user = await getSessionUserFromRequest(request)
  const secrets = getWorkerSecrets()
  return {
    user: user ? toPublicUser(user) : null,
    oauthConfigured: isGitHubOAuthConfigured(),
    localDevAuthAvailable: secrets.allowLocalDevAuth && isLocalhostUrl(request.url),
  }
})

export const listPluginsFn = createServerFn({ method: "GET" })
  .validator((input: unknown) => pluginListInputSchema.parse(input ?? {}))
  .handler(async ({ data }): Promise<RegistryPluginSummary[]> => {
    const db = getDatabase()
    const filter: PluginListFilter = {
      q: data.q,
      runtime: data.runtime,
      capability: data.capability,
      risk: data.risk,
      sort: data.sort,
      limit: data.limit,
    }
    return listPlugins(db, filter)
  })

export const getPluginDetailFn = createServerFn({ method: "GET" })
  .validator((input: unknown) => pluginIdInputSchema.parse(input))
  .handler(async ({ data }): Promise<PluginDetailView | null> => {
    const db = getDatabase()
    return getPluginDetail(db, data.pluginId)
  })

export const getLatestReleaseFn = createServerFn({ method: "GET" }).handler(async (): Promise<ReleaseSummary> =>
  fetchLatestRelease(),
)

export const getDeveloperDashboardFn = createServerFn({ method: "GET" }).handler(
  async (): Promise<DeveloperDashboardPayload> => {
    const request = getRequest()
    const user = await getSessionUserFromRequest(request)
    const secrets = getWorkerSecrets()
    const auth: AuthContextPayload = {
      user: user ? toPublicUser(user) : null,
      oauthConfigured: isGitHubOAuthConfigured(),
      localDevAuthAvailable: secrets.allowLocalDevAuth && isLocalhostUrl(request.url),
    }

    if (!user) {
      return {
        auth,
        myPlugins: [],
        pendingReviews: [],
      }
    }

    const db = getDatabase()
    const canModerate = user.role === "admin" || user.role === "reviewer"
    const [myPlugins, pendingReviews] = await Promise.all([
      listUserSubmittedPlugins(db, user.id),
      canModerate ? listPendingReviewVersions(db) : Promise.resolve([]),
    ])

    return {
      auth,
      myPlugins,
      pendingReviews,
    }
  },
)

export const reviewPluginVersionFn = createServerFn({ method: "POST" })
  .validator((input: unknown) => reviewInputSchema.parse(input))
  .handler(async ({ data }) => {
    const request = getRequest()
    const user = await getSessionUserFromRequest(request)
    if (!user) {
      throw new Error("Authentication required.")
    }
    const db = getDatabase()
    return reviewPluginVersion(db, {
      versionId: data.versionId,
      reviewer: user,
      decision: data.decision,
      notes: data.notes,
    })
  })
