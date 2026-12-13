import {
  ArrowLeftIcon,
  ArrowUpRightIcon,
  ClockIcon,
  DownloadSimpleIcon,
  FileArchiveIcon,
  SealCheckIcon,
} from "@phosphor-icons/react"
import { createFileRoute, Link, notFound } from "@tanstack/react-router"

import { PermissionDetailsList, RiskBadge, RuntimeBadge } from "../../components/plugins/PermissionBadges"
import { SettingsSchemaPreview } from "../../components/plugins/SettingsSchemaPreview"
import { Badge } from "../../components/ui/badge"
import { Button } from "../../components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../../components/ui/card"
import { Separator } from "../../components/ui/separator"
import { useI18n } from "../../lib/i18n/context"
import { getPluginDetailFn } from "../../lib/server/fns"

export const Route = createFileRoute("/plugins/$pluginId")({
  loader: async ({ params }) => {
    const detail = await getPluginDetailFn({ data: { pluginId: params.pluginId } })
    if (!detail) {
      throw notFound()
    }
    return { detail }
  },
  head: ({ loaderData }) => ({
    meta: [
      {
        title: loaderData
          ? `${loaderData.detail.plugin.name} (${loaderData.detail.plugin.id}) — ADM Plugin Hub`
          : "Plugin Detail — ADM Plugin Hub",
      },
    ],
  }),
  component: PluginDetailPage,
})

function formatBytes(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`
  }
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

function PluginDetailPage() {
  const { detail } = Route.useLoaderData()
  const { t } = useI18n()
  const { plugin } = detail

  return (
    <div className="arch-frame mx-auto flex max-w-[1320px] flex-col gap-8 px-6 py-12 sm:px-10">
      <div>
        <Button variant="ghost" size="sm" render={<Link to="/plugins" />} nativeButton={false}>
          <ArrowLeftIcon data-icon="inline-start" />
          {t.plugins.detail.backToHub}
        </Button>
      </div>

      <Card>
        <CardContent className="flex flex-col justify-between gap-6 pt-6 lg:flex-row lg:items-start">
          <div className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="text-2xl font-semibold tracking-tight sm:text-3xl">{plugin.name}</h1>
              {plugin.isOfficial ? (
                <Badge variant="default">
                  <SealCheckIcon data-icon="inline-start" weight="fill" />
                  {t.plugins.officialBadge}
                </Badge>
              ) : null}
            </div>

            <p className="font-mono text-xs text-muted-foreground">
              {plugin.id} · v{plugin.latestVersion} · by {plugin.author}
            </p>

            <p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">{plugin.description}</p>

            <div className="flex flex-wrap items-center gap-2 pt-1">
              <RuntimeBadge runtime={plugin.runtime} />
              <RiskBadge riskLevel={plugin.riskLevel} />
              {plugin.capabilities.map((cap) => (
                <Badge key={cap} variant="outline" className="font-mono text-xs">
                  {cap}
                </Badge>
              ))}
            </div>

            {plugin.hostPatterns.length > 0 ? (
              <div className="flex flex-wrap items-center gap-1.5 pt-1">
                <span className="text-xs font-medium text-muted-foreground">Hosts:</span>
                {plugin.hostPatterns.map((host) => (
                  <Badge key={host} variant="secondary" className="font-mono text-xs">
                    {host}
                  </Badge>
                ))}
              </div>
            ) : null}
          </div>

          <div className="flex shrink-0 flex-col gap-2.5 sm:min-w-60">
            {plugin.status === "published" ? (
              <Button
                size="lg"
                render={<a href={`/api/v1/plugins/${encodeURIComponent(plugin.id)}/download`} />}
                nativeButton={false}
              >
                <DownloadSimpleIcon data-icon="inline-start" />
                {t.plugins.detail.downloadZip}
              </Button>
            ) : (
              <Badge variant="outline" className="justify-center py-2 font-mono">
                Status: {plugin.status}
              </Badge>
            )}

            <div className="flex items-center justify-between rounded-lg border border-border bg-muted/50 px-3.5 py-2 text-xs">
              <span className="text-muted-foreground">Downloads</span>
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
                Source Repository
                <ArrowUpRightIcon data-icon="inline-end" />
              </Button>
            ) : null}
          </div>
        </CardContent>
      </Card>

      <div className="grid gap-6 lg:grid-cols-12">
        <div className="flex flex-col gap-6 lg:col-span-8">
          <Card>
            <CardHeader>
              <CardTitle>{t.plugins.detail.permissionsTitle}</CardTitle>
            </CardHeader>
            <CardContent>
              <PermissionDetailsList report={detail.latestRiskReport} />
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>{t.plugins.detail.settingsTitle}</CardTitle>
            </CardHeader>
            <CardContent>
              <SettingsSchemaPreview schema={detail.latestSettingsSchema} />
            </CardContent>
          </Card>

          {detail.latestManifest ? (
            <Card>
              <CardHeader>
                <CardTitle>{t.plugins.detail.manifestTitle}</CardTitle>
                <CardDescription className="font-mono text-xs">JSON Schema Draft 2020-12</CardDescription>
              </CardHeader>
              <CardContent>
                <pre className="max-h-96 overflow-auto rounded-lg border border-terminal-border bg-terminal p-4 font-mono text-xs leading-relaxed text-terminal-foreground">
                  <code>{JSON.stringify(detail.latestManifest, null, 2)}</code>
                </pre>
              </CardContent>
            </Card>
          ) : null}
        </div>

        <aside className="flex flex-col gap-6 lg:col-span-4">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2 text-sm">
                <FileArchiveIcon className="size-4 text-primary" weight="duotone" />
                {t.plugins.detail.installTitle}
              </CardTitle>
            </CardHeader>
            <CardContent>
              <ol className="flex list-decimal flex-col gap-2 pl-4 text-xs leading-relaxed text-muted-foreground">
                {t.plugins.detail.installSteps.map((step) => (
                  <li key={step}>{step.replaceAll("{id}", plugin.id)}</li>
                ))}
              </ol>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2 text-sm">
                <ClockIcon className="size-4 text-primary" weight="duotone" />
                {t.plugins.detail.versionsTitle}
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
                    <span>{ver.createdAt.slice(0, 10)}</span>
                  </div>
                  <p className="truncate font-mono text-xs text-muted-foreground">SHA-256: {ver.sha256}</p>
                </div>
              ))}
            </CardContent>
          </Card>

          {detail.auditLogs.length > 0 ? (
            <Card>
              <CardHeader>
                <CardTitle className="text-sm">{t.plugins.detail.auditTitle}</CardTitle>
              </CardHeader>
              <CardContent>
                <ul className="flex flex-col gap-3 text-xs">
                  {detail.auditLogs.slice(0, 6).map((log) => (
                    <li key={log.id} className="border-l-2 border-primary/40 pl-3">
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
  )
}
