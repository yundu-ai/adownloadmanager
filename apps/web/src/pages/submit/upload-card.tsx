import { CheckCircleIcon } from "@phosphor-icons/react/dist/icons/CheckCircle"
import { FileArchiveIcon } from "@phosphor-icons/react/dist/icons/FileArchive"
import { SparkleIcon } from "@phosphor-icons/react/dist/icons/Sparkle"
import { UploadSimpleIcon } from "@phosphor-icons/react/dist/icons/UploadSimple"
import { WarningIcon } from "@phosphor-icons/react/dist/icons/Warning"
import { Link } from "@tanstack/react-router"
import { startTransition, useState, ViewTransition } from "react"
import { useTranslation } from "react-i18next"

import type { PluginArchiveInspection } from "@adm/plugin-contract"

import { PermissionDetailsList, RiskBadge, RuntimeBadge } from "@/components/common/plugins/permission-badges"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
import { Textarea } from "@/components/ui/textarea"
import type { PublicUser } from "@/server/auth"

import { createSampleZipFile } from "./sample-archive"

interface UploadCardProps {
  user: PublicUser
  onUploaded: () => Promise<void>
}

export function UploadCard({ user, onUploaded }: UploadCardProps) {
  const { t } = useTranslation("submit")

  const [selectedFile, setSelectedFile] = useState<File | null>(null)
  const [precheck, setPrecheck] = useState<PluginArchiveInspection | null>(null)
  const [precheckError, setPrecheckError] = useState<string | null>(null)
  const [summary, setSummary] = useState("")
  const [changelog, setChangelog] = useState("")
  const [repositoryUrl, setRepositoryUrl] = useState("")
  const [submitting, setSubmitting] = useState(false)
  const [uploadResult, setUploadResult] = useState<{
    ok: boolean
    message: string
    pluginId?: string
    reviewStatus?: string
  } | null>(null)

  async function inspectSelectedFile(file: File | null) {
    startTransition(() => {
      setSelectedFile(file)
      setPrecheck(null)
      setPrecheckError(null)
      setUploadResult(null)
    })
    if (!file) {
      return
    }
    try {
      const [{ inspectPluginArchive, PluginArchiveError }, buffer] = await Promise.all([
        import("@adm/plugin-contract"),
        file.arrayBuffer(),
      ])
      try {
        const inspected = await inspectPluginArchive(new Uint8Array(buffer))
        startTransition(() => {
          setPrecheck(inspected)
          setSummary((prev) => prev || inspected.manifest.description || "")
        })
      } catch (error) {
        startTransition(() => {
          if (error instanceof PluginArchiveError) {
            setPrecheckError(`${error.code}: ${error.message}`)
          } else {
            setPrecheckError(error instanceof Error ? error.message : "Archive inspection failed.")
          }
        })
      }
    } catch (error) {
      startTransition(() => {
        setPrecheckError(error instanceof Error ? error.message : "Archive inspection failed.")
      })
    }
  }

  async function handleDemoClick(sensitive: boolean) {
    const file = await createSampleZipFile(sensitive)
    await inspectSelectedFile(file)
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
        startTransition(() => {
          setUploadResult({
            ok: false,
            message: payload.error || "Upload failed.",
          })
        })
        return
      }

      startTransition(() => {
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
      })
      await onUploaded()
    } catch (error) {
      startTransition(() => {
        setUploadResult({
          ok: false,
          message: error instanceof Error ? error.message : "Network error during upload.",
        })
      })
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <Card>
      <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <CardTitle>{t("uploadCardTitle")}</CardTitle>
          <CardDescription>{t("uploadCardDesc")}</CardDescription>
        </div>
        <Badge variant="secondary" className="font-mono">
          @{user.login} · {user.role}
        </Badge>
      </CardHeader>
      <CardContent>
        <form onSubmit={(event) => void handleUploadSubmit(event)} className="flex flex-col gap-6">
          <div className="flex flex-col items-center gap-3 rounded-xl border border-dashed border-border bg-muted/30 p-6 text-center">
            <FileArchiveIcon className="size-8 text-primary" weight="duotone" />
            <div className="flex flex-wrap items-center justify-center gap-2.5">
              <Button render={<label className="cursor-pointer" />} nativeButton={false}>
                <UploadSimpleIcon data-icon="inline-start" />
                {t("chooseFile")}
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

              <Button type="button" variant="outline" onClick={() => void handleDemoClick(false)}>
                <SparkleIcon data-icon="inline-start" weight="duotone" />
                {t("generateDemoBtn")}
              </Button>

              <Button type="button" variant="outline" onClick={() => void handleDemoClick(true)}>
                <WarningIcon data-icon="inline-start" weight="duotone" />
                {t("generateSensitiveDemoBtn")}
              </Button>
            </div>

            {selectedFile ? (
              <p className="font-mono text-xs text-muted-foreground">
                Selected: {selectedFile.name} ({selectedFile.size.toLocaleString()} bytes)
              </p>
            ) : null}
          </div>

          {precheckError ? (
            <ViewTransition enter="fade-in" exit="fade-out" default="none">
              <Alert variant="destructive">
                <WarningIcon weight="duotone" />
                <AlertTitle>{t("precheckInvalid")}</AlertTitle>
                <AlertDescription className="font-mono text-xs">{precheckError}</AlertDescription>
              </Alert>
            </ViewTransition>
          ) : null}

          {precheck ? (
            <ViewTransition enter="fade-in" exit="fade-out" default="none">
              <div className="flex flex-col gap-3 rounded-lg border border-border bg-muted/20 p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-xs font-semibold text-foreground">
                    <CheckCircleIcon className="size-4 text-status-ok" weight="duotone" />
                    <span>
                      {t("precheckValid")}: {precheck.manifest.id} v{precheck.manifest.version}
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
            </ViewTransition>
          ) : null}

          <FieldGroup>
            <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,18rem),1fr))] gap-4">
              <Field>
                <FieldLabel htmlFor="summary">{t("summaryLabel")}</FieldLabel>
                <Input
                  id="summary"
                  type="text"
                  value={summary}
                  onChange={(event) => setSummary(event.target.value)}
                />
              </Field>

              <Field>
                <FieldLabel htmlFor="repo">{t("repoLabel")}</FieldLabel>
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
              <FieldLabel htmlFor="changelog">{t("changelogLabel")}</FieldLabel>
              <Textarea
                id="changelog"
                className="min-h-[3lh] max-h-[12lh] resize-none"
                value={changelog}
                onChange={(event) => setChangelog(event.target.value)}
                placeholder="Initial release..."
              />
            </Field>
          </FieldGroup>

          {uploadResult ? (
            <ViewTransition enter="fade-in" exit="fade-out" default="none">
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
            </ViewTransition>
          ) : null}

          <div>
            <Button type="submit" size="lg" disabled={!selectedFile || Boolean(precheckError) || submitting}>
              {submitting ? <Spinner data-icon="inline-start" /> : <UploadSimpleIcon data-icon="inline-start" />}
              {submitting ? t("uploading") : t("submitBtn")}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  )
}
