import {
  CheckCircleIcon,
  FileArchiveIcon,
  GithubLogoIcon,
  SparkleIcon,
  UploadSimpleIcon,
  WarningIcon,
  WrenchIcon,
} from "@phosphor-icons/react"
import { createFileRoute, Link, useRouter } from "@tanstack/react-router"
import { strToU8, zipSync } from "fflate"
import { useState } from "react"
import { z } from "zod"

import { inspectPluginArchive, PluginArchiveError } from "@adm/plugin-contract"
import type { PluginArchiveInspection } from "@adm/plugin-contract"

import { PermissionDetailsList, RiskBadge, RuntimeBadge } from "../components/plugins/PermissionBadges"
import { ReviewQueuePanel } from "../components/submit/ReviewQueuePanel"
import { Alert, AlertDescription, AlertTitle } from "../components/ui/alert"
import { Badge } from "../components/ui/badge"
import { Button } from "../components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card"
import { Field, FieldGroup, FieldLabel } from "../components/ui/field"
import { Input } from "../components/ui/input"
import { Spinner } from "../components/ui/spinner"
import { Textarea } from "../components/ui/textarea"
import { useI18n } from "../lib/i18n/context"
import { getDeveloperDashboardFn } from "../lib/server/fns"

const submitSearchSchema = z.object({
  auth_error: z.string().optional().catch(undefined),
})

export const Route = createFileRoute("/submit")({
  validateSearch: (search) => submitSearchSchema.parse(search),
  loader: async () => getDeveloperDashboardFn(),
  head: () => ({
    meta: [{ title: "Publish Plugin — ADM Plugin Hub" }],
  }),
  component: SubmitPluginPage,
})

function createSampleZipFile(sensitive: boolean): File {
  const stamp = Math.floor(Date.now() / 1000) % 10000
  const version = `1.0.${stamp}`
  const manifest = sensitive
    ? {
        $schema: "https://adm.dev/schemas/plugin/manifest.schema.json",
        schema_version: 1,
        id: "community.demo-resolver",
        name: "Community Media Resolver Demo",
        version,
        description: "Sample JS plugin declaring a scoped outbound network permission for review testing.",
        author: "Community Developer",
        runtime: "js",
        entry: "plugin.js",
        host_patterns: ["example.com", "*.example.com"],
        capabilities: ["capture", "resolve_url"],
        permissions: {
          network: { domains: ["api.example.com"] },
        },
      }
    : {
        $schema: "https://adm.dev/schemas/plugin/manifest.schema.json",
        schema_version: 1,
        id: "community.demo-naming",
        name: "Community Smart Naming Demo",
        version,
        description: "Zero-permission declarative Capture Rule sample for instant auto-publish.",
        author: "Community Developer",
        runtime: "declarative",
        host_patterns: ["example.org"],
        capabilities: ["capture"],
        capture: {
          host_patterns: ["example.org"],
          fields: {
            title: [{ kind: "dom", scope: "document", selectors: ["h1"] }],
          },
        },
      }

  const entries: Record<string, Uint8Array> = {
    "manifest.json": strToU8(JSON.stringify(manifest, null, 2)),
  }
  if (sensitive) {
    entries["plugin.js"] = strToU8(
      "export function resolveUrl(req) { return { candidates: [], title: req?.page_title ?? null }; }\n",
    )
  }
  const archive = zipSync(entries)
  const copy = new Uint8Array(archive.byteLength)
  copy.set(archive)
  return new File([copy], `${manifest.id}-${version}.zip`, { type: "application/zip" })
}

function SubmitPluginPage() {
  const data = Route.useLoaderData()
  const { auth_error: authError } = Route.useSearch()
  const router = useRouter()
  const { t } = useI18n()

  const [selectedFile, setSelectedFile] = useState<File | null>(null)
  const [precheck, setPrecheck] = useState<PluginArchiveInspection | null>(null)
  const [precheckError, setPrecheckError] = useState<string | null>(null)
  const [summary, setSummary] = useState("")
  const [changelog, setChangelog] = useState("")
  const [repositoryUrl, setRepositoryUrl] = useState("")
  const [submitting, setSubmitting] = useState(false)
  const [devLoggingIn, setDevLoggingIn] = useState(false)
  const [uploadResult, setUploadResult] = useState<{
    ok: boolean
    message: string
    pluginId?: string
    reviewStatus?: string
  } | null>(null)

  async function inspectSelectedFile(file: File | null) {
    setSelectedFile(file)
    setPrecheck(null)
    setPrecheckError(null)
    setUploadResult(null)
    if (!file) {
      return
    }
    try {
      const bytes = new Uint8Array(await file.arrayBuffer())
      const inspected = await inspectPluginArchive(bytes)
      setPrecheck(inspected)
      if (!summary) {
        setSummary(inspected.manifest.description ?? "")
      }
    } catch (error) {
      if (error instanceof PluginArchiveError) {
        setPrecheckError(`${error.code}: ${error.message}`)
      } else {
        setPrecheckError(error instanceof Error ? error.message : "Archive inspection failed.")
      }
    }
  }

  async function handleDevLogin() {
    setDevLoggingIn(true)
    try {
      const resp = await fetch("/api/auth/dev-login", { method: "POST" })
      if (resp.ok) {
        await router.invalidate()
        window.location.reload()
      }
    } finally {
      setDevLoggingIn(false)
    }
  }

  async function handleUploadSubmit(event: React.FormEvent) {
    event.preventDefault()
    if (!selectedFile) {
      return
    }
    setSubmitting(true)
    setUploadResult(null)
    try {
      const formData = new FormData()
      formData.append("archive", selectedFile)
      formData.append("summary", summary)
      formData.append("changelog", changelog)
      formData.append("repositoryUrl", repositoryUrl)

      const resp = await fetch("/api/v1/plugins/upload", {
        method: "POST",
        body: formData,
      })
      const payload = (await resp.json()) as {
        ok?: boolean
        error?: string
        pluginId?: string
        version?: string
        reviewStatus?: string
      }

      if (!resp.ok || !payload.ok) {
        setUploadResult({
          ok: false,
          message: payload.error || "Upload failed.",
        })
        return
      }

      setUploadResult({
        ok: true,
        pluginId: payload.pluginId,
        reviewStatus: payload.reviewStatus,
        message:
          payload.reviewStatus === "approved"
            ? `Published ${payload.pluginId} v${payload.version} to ADM Plugin Hub.`
            : `Submitted ${payload.pluginId} v${payload.version} to the sensitive-permission review queue.`,
      })
      setSelectedFile(null)
      setPrecheck(null)
      setSummary("")
      setChangelog("")
      await router.invalidate()
    } catch (error) {
      setUploadResult({
        ok: false,
        message: error instanceof Error ? error.message : "Network error during upload.",
      })
    } finally {
      setSubmitting(false)
    }
  }

  const user = data.auth.user

  return (
    <div className="arch-frame mx-auto flex max-w-[1320px] flex-col gap-8 px-6 py-14 sm:px-10">
      <div className="flex flex-col gap-2">
        <h1 className="text-3xl font-semibold tracking-tight">{t.submit.title}</h1>
        <p className="max-w-3xl text-sm leading-relaxed text-muted-foreground">{t.submit.subtitle}</p>
      </div>

      {authError ? (
        <Alert variant="destructive">
          <WarningIcon weight="duotone" />
          <AlertTitle>Authentication notice: {authError}</AlertTitle>
          {authError === "github_oauth_not_configured" ? (
            <AlertDescription>{t.submit.oauthNotConfigured}</AlertDescription>
          ) : null}
        </Alert>
      ) : null}

      {!user ? (
        <Card>
          <CardHeader>
            <CardTitle>{t.submit.signInPromptTitle}</CardTitle>
            <CardDescription>{t.submit.signInPromptDesc}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            {!data.auth.oauthConfigured ? (
              <Alert>
                <WarningIcon weight="duotone" />
                <AlertDescription>{t.submit.oauthNotConfigured}</AlertDescription>
              </Alert>
            ) : null}

            <div className="flex flex-wrap items-center gap-3">
              <Button size="lg" render={<a href="/api/auth/github?returnTo=/submit" />} nativeButton={false}>
                <GithubLogoIcon data-icon="inline-start" weight="fill" />
                {t.submit.signInGitHub}
              </Button>

              {data.auth.localDevAuthAvailable ? (
                <Button size="lg" variant="outline" disabled={devLoggingIn} onClick={handleDevLogin}>
                  {devLoggingIn ? <Spinner data-icon="inline-start" /> : <WrenchIcon data-icon="inline-start" />}
                  {t.submit.devLoginBtn}
                </Button>
              ) : null}
            </div>
          </CardContent>
        </Card>
      ) : (
        <div className="flex flex-col gap-8">
          <Card>
            <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-3">
              <div className="flex flex-col gap-1">
                <CardTitle>{t.submit.uploadCardTitle}</CardTitle>
                <CardDescription>{t.submit.uploadCardDesc}</CardDescription>
              </div>
              <Badge variant="secondary" className="font-mono">
                @{user.login} · {user.role}
              </Badge>
            </CardHeader>
            <CardContent>
              <form onSubmit={handleUploadSubmit} className="flex flex-col gap-6">
                <div className="flex flex-col items-center gap-3 rounded-xl border border-dashed border-border bg-muted/30 p-6 text-center">
                  <FileArchiveIcon className="size-8 text-primary" weight="duotone" />
                  <div className="flex flex-wrap items-center justify-center gap-2.5">
                    <Button render={<label className="cursor-pointer" />} nativeButton={false}>
                      <UploadSimpleIcon data-icon="inline-start" />
                      {t.submit.chooseFile}
                      <input
                        type="file"
                        accept=".zip,application/zip"
                        className="sr-only"
                        onChange={(event) => {
                          const file = event.target.files?.[0] ?? null
                          void inspectSelectedFile(file)
                        }}
                      />
                    </Button>

                    <Button
                      type="button"
                      variant="outline"
                      onClick={() => void inspectSelectedFile(createSampleZipFile(false))}
                    >
                      <SparkleIcon data-icon="inline-start" weight="duotone" />
                      {t.submit.generateDemoBtn}
                    </Button>

                    <Button
                      type="button"
                      variant="outline"
                      onClick={() => void inspectSelectedFile(createSampleZipFile(true))}
                    >
                      <WarningIcon data-icon="inline-start" weight="duotone" />
                      {t.submit.generateSensitiveDemoBtn}
                    </Button>
                  </div>

                  {selectedFile ? (
                    <p className="font-mono text-xs text-muted-foreground">
                      Selected: {selectedFile.name} ({selectedFile.size.toLocaleString()} bytes)
                    </p>
                  ) : null}
                </div>

                {precheckError ? (
                  <Alert variant="destructive">
                    <WarningIcon weight="duotone" />
                    <AlertTitle>{t.submit.precheckInvalid}</AlertTitle>
                    <AlertDescription className="font-mono text-xs">{precheckError}</AlertDescription>
                  </Alert>
                ) : null}

                {precheck ? (
                  <div className="flex flex-col gap-3 rounded-lg border border-border bg-muted/20 p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2 text-xs font-semibold text-foreground">
                        <CheckCircleIcon className="size-4 text-status-ok" weight="duotone" />
                        <span>
                          {t.submit.precheckValid}: {precheck.manifest.id} v{precheck.manifest.version}
                        </span>
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        <RuntimeBadge runtime={precheck.manifest.runtime} />
                        <RiskBadge riskLevel={precheck.risk.riskLevel} />
                      </div>
                    </div>
                    <PermissionDetailsList report={precheck.risk} />
                    <p className="font-mono text-xs text-muted-foreground">
                      SHA-256: {precheck.sha256} · Files: {precheck.filePaths.join(", ")}
                    </p>
                  </div>
                ) : null}

                <FieldGroup>
                  <div className="grid gap-4 sm:grid-cols-2">
                    <Field>
                      <FieldLabel htmlFor="summary">{t.submit.summaryLabel}</FieldLabel>
                      <Input
                        id="summary"
                        type="text"
                        value={summary}
                        onChange={(event) => setSummary(event.target.value)}
                      />
                    </Field>

                    <Field>
                      <FieldLabel htmlFor="repo">{t.submit.repoLabel}</FieldLabel>
                      <Input
                        id="repo"
                        type="url"
                        placeholder="https://github.com/you/adm-plugin-..."
                        value={repositoryUrl}
                        onChange={(event) => setRepositoryUrl(event.target.value)}
                      />
                    </Field>
                  </div>

                  <Field>
                    <FieldLabel htmlFor="changelog">{t.submit.changelogLabel}</FieldLabel>
                    <Textarea
                      id="changelog"
                      rows={3}
                      value={changelog}
                      onChange={(event) => setChangelog(event.target.value)}
                      placeholder="Initial release..."
                    />
                  </Field>
                </FieldGroup>

                {uploadResult ? (
                  <Alert variant={uploadResult.ok ? "default" : "destructive"}>
                    {uploadResult.ok ? (
                      <CheckCircleIcon weight="duotone" className="text-status-ok" />
                    ) : (
                      <WarningIcon weight="duotone" />
                    )}
                    <AlertTitle>{uploadResult.message}</AlertTitle>
                    {uploadResult.ok && uploadResult.pluginId ? (
                      <AlertDescription>
                        <Link
                          to="/plugins/$pluginId"
                          params={{ pluginId: uploadResult.pluginId }}
                          className="font-medium text-primary underline"
                        >
                          Open {uploadResult.pluginId}
                        </Link>
                      </AlertDescription>
                    ) : null}
                  </Alert>
                ) : null}

                <div>
                  <Button type="submit" size="lg" disabled={!selectedFile || Boolean(precheckError) || submitting}>
                    {submitting ? <Spinner data-icon="inline-start" /> : <UploadSimpleIcon data-icon="inline-start" />}
                    {submitting ? t.submit.uploading : t.submit.submitBtn}
                  </Button>
                </div>
              </form>
            </CardContent>
          </Card>

          <ReviewQueuePanel
            myPlugins={data.myPlugins}
            pendingReviews={data.pendingReviews}
            canModerate={user.role === "admin" || user.role === "reviewer"}
            onModerated={async () => {
              await router.invalidate()
            }}
          />
        </div>
      )}
    </div>
  )
}
