import { ArrowLeftIcon } from "@phosphor-icons/react/dist/icons/ArrowLeft"
import { ArrowUpRightIcon } from "@phosphor-icons/react/dist/icons/ArrowUpRight"
import { ClockIcon } from "@phosphor-icons/react/dist/icons/Clock"
import { DownloadSimpleIcon } from "@phosphor-icons/react/dist/icons/DownloadSimple"
import { FileArchiveIcon } from "@phosphor-icons/react/dist/icons/FileArchive"
import { SealCheckIcon } from "@phosphor-icons/react/dist/icons/SealCheck"
import { ViewTransition } from "react"
import { useTranslation } from "react-i18next"

import type { PluginDetailView } from "@adm/db"

import { PageTransition } from "@/components/common/motion/page-transition"
import { TransitionLink } from "@/components/common/motion/transition-link"
import { PermissionDetailsList, RiskBadge, RuntimeBadge } from "@/components/common/plugins/permission-badges"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { CodeBlock } from "@/components/ui/code-block"
import { Separator } from "@/components/ui/separator"

import { SettingsSchemaPreview } from "./settings-schema-preview"

function formatBytes(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`
  }
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export function PluginDetailPage({ detail }: { detail: PluginDetailView }) {
  const { t } = useTranslation("plugins")
  const { plugin } = detail
  const rawSteps = t("detail.installSteps", { id: plugin.id, returnObjects: true })
  const installSteps = Array.isArray(rawSteps) ? (rawSteps as string[]) : []

  return (
    <PageTransition mode="directional">
      <div className="flex flex-col gap-8 py-[clamp(2rem,1.5rem+2vw,3.5rem)]">
        <div>
          <Button
            variant="ghost"
            size="sm"
            render={<TransitionLink to="/plugins" transitionType="nav-back" />}
            nativeButton={false}
          >
            <ArrowLeftIcon data-icon="inline-start" />
            {t("detail.backToHub")}
          </Button>
        </div>

        <Card>
          <CardContent className="flex flex-wrap items-start justify-between gap-6 pbs-6">
            <div className="flex basis-0 grow-[999] [min-inline-size:min(100%,56%)] flex-col gap-3">
              <div className="flex flex-wrap items-center gap-2">
                <ViewTransition name={`plugin-title-${plugin.id}`} share="text-morph" default="none">
                  <h1 className="font-display text-[length:var(--text-page)] leading-tight font-semibold tracking-tight">
                    {plugin.name}
                  </h1>
                </ViewTransition>
                {plugin.isOfficial ? (
                  <Badge variant="default">
                    <SealCheckIcon data-icon="inline-start" weight="fill" />
                    {t("officialBadge")}
                  </Badge>
                ) : null}
              </div>

              <p className="font-mono text-xs text-muted-foreground">
                {plugin.id} · v{plugin.latestVersion} · by {plugin.author}
              </p>

              <p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">{plugin.description}</p>

              <div className="flex flex-wrap items-center gap-2 pbs-1">
                <RuntimeBadge runtime={plugin.runtime} />
                <RiskBadge riskLevel={plugin.riskLevel} />
                {plugin.capabilities.map((cap) => (
                  <Badge key={cap} variant="outline" className="font-mono text-xs">
                    {cap}
                  </Badge>
                ))}
              </div>

              {plugin.hostPatterns.length > 0 ? (
                <div className="flex flex-wrap items-center gap-1.5 pbs-1">
                  <span className="text-xs font-medium text-muted-foreground">{t("detail.hostsLabel")}</span>
                  {plugin.hostPatterns.map((host) => (
                    <Badge key={host} variant="secondary" className="font-mono text-xs">
                      {host}
                    </Badge>
                  ))}
                </div>
              ) : null}
            </div>

            <div className="flex basis-60 grow flex-col gap-2.5 sm:max-w-72">
              {plugin.status === "published" ? (
                <Button
                  size="lg"
                  render={<a href={`/api/v1/plugins/${encodeURIComponent(plugin.id)}/download`} />}
                  nativeButton={false}
                >
                  <DownloadSimpleIcon data-icon="inline-start" />
                  {t("detail.downloadZip")}
                </Button>
              ) : (
                <Badge variant="outline" className="justify-center py-2 font-mono">
                  Status: {plugin.status}
                </Badge>
              )}

              <div className="flex items-center justify-between rounded-lg border border-border bg-muted/50 px-3.5 py-2 text-xs">
                <span className="text-muted-foreground">{t("detail.downloadsLabel")}</span>
                <span className="font-mono font-semibold text-foreground tabular-nums">
                  {plugin.downloadCount.toLocaleString()}
                </span>
              </div>

              {plugin.repositoryUrl ? (
                <Button
                  variant="outline"
                  render={<a href={plugin.repositoryUrl} target="_blank" rel="noreferrer" />}
                  nativeButton={false}
                >
                  {t("detail.sourceRepo")}
                  <ArrowUpRightIcon data-icon="inline-end" />
                </Button>
              ) : null}
            </div>
          </CardContent>
        </Card>

        <div className="flex flex-wrap items-start gap-6">
          <div className="flex basis-0 grow-[999] [min-inline-size:min(100%,58%)] flex-col gap-6">
            <Card>
              <CardHeader>
                <CardTitle>{t("detail.permissionsTitle")}</CardTitle>
              </CardHeader>
              <CardContent>
                <PermissionDetailsList report={detail.latestRiskReport} />
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>{t("detail.settingsTitle")}</CardTitle>
              </CardHeader>
              <CardContent>
                <SettingsSchemaPreview schema={detail.latestSettingsSchema} />
              </CardContent>
            </Card>

            {detail.latestManifest ? (
              <Card>
                <CardHeader>
                  <CardTitle>{t("detail.manifestTitle")}</CardTitle>
                  <CardDescription className="font-mono text-xs">JSON Schema Draft 2020-12</CardDescription>
                </CardHeader>
                <CardContent>
                  <CodeBlock
                    code={JSON.stringify(detail.latestManifest, null, 2)}
                    language="json"
                    maxHeightClass="max-h-96"
                  />
                </CardContent>
              </Card>
            ) : null}
          </div>

          <aside className="flex basis-80 grow flex-col gap-6">
            <Card>
              <CardHeader>
                <CardTitle className="flex items-center gap-2 text-sm">
                  <FileArchiveIcon className="size-4 text-primary" weight="duotone" />
                  {t("detail.installTitle")}
                </CardTitle>
              </CardHeader>
              <CardContent>
                <ol className="flex list-decimal flex-col gap-2 ps-4 text-xs leading-relaxed text-muted-foreground">
                  {installSteps.map((step) => (
                    <li key={step}>{step}</li>
                  ))}
                </ol>
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle className="flex items-center gap-2 text-sm">
                  <ClockIcon className="size-4 text-primary" weight="duotone" />
                  {t("detail.versionsTitle")}
                </CardTitle>
              </CardHeader>
              <CardContent className="flex flex-col gap-3">
                {detail.versions.map((ver) => (
                  <div
                    key={ver.id}
                    className="flex flex-col gap-1.5 rounded-lg border border-border bg-muted/30 p-3 text-xs"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-mono font-semibold text-foreground">v{ver.version}</span>
                      <Badge variant="secondary" className="font-mono text-xs">
                        {ver.reviewStatus}
                      </Badge>
                    </div>
                    <p className="text-muted-foreground">{ver.changelog}</p>
                    <Separator />
                    <div className="flex items-center justify-between font-mono text-xs text-muted-foreground tabular-nums">
                      <span>{formatBytes(ver.archiveSizeBytes)}</span>
                      <time>{ver.createdAt.slice(0, 10)}</time>
                    </div>
                    <p className="truncate font-mono text-xs text-muted-foreground">SHA-256: {ver.sha256}</p>
                  </div>
                ))}
              </CardContent>
            </Card>

            {detail.auditLogs.length > 0 ? (
              <Card>
                <CardHeader>
                  <CardTitle className="text-sm">{t("detail.auditTitle")}</CardTitle>
                </CardHeader>
                <CardContent>
                  <ul className="flex flex-col gap-3 text-xs">
                    {detail.auditLogs.slice(0, 6).map((log) => (
                      <li key={log.id} className="border-s-2 border-primary/40 ps-3">
                        <div className="font-mono font-semibold text-foreground">
                          {log.action} · v{log.version}
                        </div>
                        <p className="text-muted-foreground">{log.detail}</p>
                      </li>
                    ))}
                  </ul>
                </CardContent>
              </Card>
            ) : null}
          </aside>
        </div>
      </div>
    </PageTransition>
  )
}
