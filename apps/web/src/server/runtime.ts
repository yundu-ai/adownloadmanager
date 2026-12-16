import { env as cfEnv } from "cloudflare:workers"

import { type AdmDatabase, createDb } from "@adm/db"

// Secrets injected via `.dev.vars` (local) or `wrangler secret put` (production)
// may be absent from the generated Env type, so read them safely at runtime.
export interface WorkerSecretValues {
  githubClientId: string | undefined
  githubClientSecret: string | undefined
  allowLocalDevAuth: boolean
}

export function getWorkerEnv(): Env {
  return cfEnv
}

export function getWorkerSecrets(): WorkerSecretValues {
  const raw = cfEnv as unknown as Record<string, unknown>
  function readStr(key: string): string | undefined {
    const val = raw[key]
    return typeof val === "string" && val.trim().length > 0 ? val.trim() : undefined
  }
  return {
    githubClientId: readStr("GITHUB_CLIENT_ID"),
    githubClientSecret: readStr("GITHUB_CLIENT_SECRET"),
    allowLocalDevAuth: readStr("ALLOW_LOCAL_DEV_AUTH") === "true",
  }
}

export function getAdminLogins(): string[] {
  const raw = cfEnv.ADMIN_GITHUB_LOGINS ?? ""
  return raw
    .split(",")
    .map((item) => item.trim())
    .filter(Boolean)
}

export function getDatabase(): AdmDatabase {
  return createDb(cfEnv.DB)
}

export function getPluginsBucket(): R2Bucket | undefined {
  return (cfEnv as unknown as { PLUGINS_BUCKET?: R2Bucket }).PLUGINS_BUCKET
}

export function logInfo(event: string, fields: Record<string, unknown> = {}): void {
  console.log(
    JSON.stringify({
      level: "info",
      event,
      timestamp: new Date().toISOString(),
      ...fields,
    }),
  )
}

export function logError(event: string, error: unknown, fields: Record<string, unknown> = {}): void {
  console.error(
    JSON.stringify({
      level: "error",
      event,
      error: error instanceof Error ? error.message : String(error),
      timestamp: new Date().toISOString(),
      ...fields,
    }),
  )
}
