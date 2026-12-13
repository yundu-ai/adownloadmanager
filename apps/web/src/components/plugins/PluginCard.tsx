import { ArrowUpRightIcon, DownloadSimpleIcon, SealCheckIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"

import type { RegistryPluginSummary } from "@adm/plugin-contract"

import { useI18n } from "../../lib/i18n/context"
import { Badge } from "../ui/badge"
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "../ui/card"
import { RiskBadge, RuntimeBadge } from "./PermissionBadges"

interface PluginCardProps {
  plugin: RegistryPluginSummary
}

export function PluginCard({ plugin }: PluginCardProps) {
  const { t } = useI18n()

  return (
    <Link to="/plugins/$pluginId" params={{ pluginId: plugin.id }} className="group block h-full no-underline">
      <Card className="flex h-full flex-col justify-between transition-colors group-hover:border-primary/60">
        <CardHeader className="flex flex-col gap-2">
          <div className="flex items-start justify-between gap-2">
            <div className="flex min-w-0 flex-col gap-1">
              <div className="flex items-center gap-2">
                <CardTitle className="truncate text-base group-hover:text-primary">{plugin.name}</CardTitle>
                {plugin.isOfficial ? (
                  <Badge variant="default" className="shrink-0">
                    <SealCheckIcon data-icon="inline-start" weight="fill" />
                    {t.plugins.officialBadge}
                  </Badge>
                ) : null}
              </div>
              <CardDescription className="truncate font-mono text-xs">
                {plugin.id} · v{plugin.latestVersion}
              </CardDescription>
            </div>
            <ArrowUpRightIcon className="size-4 shrink-0 text-muted-foreground transition-transform group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-primary" />
          </div>
          <p className="line-clamp-2 text-sm leading-relaxed text-muted-foreground">{plugin.summary}</p>
        </CardHeader>

        <CardContent className="flex flex-col gap-2.5">
          <div className="flex flex-wrap gap-1.5">
            <RuntimeBadge runtime={plugin.runtime} />
            <RiskBadge riskLevel={plugin.riskLevel} />
          </div>
          <div className="flex flex-wrap gap-1.5">
            {plugin.capabilities.map((cap) => (
              <Badge key={cap} variant="outline" className="font-mono text-xs">
                {cap}
              </Badge>
            ))}
            {plugin.hostPatterns.slice(0, 2).map((host) => (
              <Badge key={host} variant="secondary" className="font-mono text-xs">
                {host}
              </Badge>
            ))}
            {plugin.hostPatterns.length > 2 ? (
              <Badge variant="secondary" className="font-mono text-xs">
                +{plugin.hostPatterns.length - 2}
              </Badge>
            ) : null}
          </div>
        </CardContent>

        <CardFooter className="flex items-center justify-between border-t border-border pt-3 text-xs text-muted-foreground">
          <span className="truncate">{plugin.author}</span>
          <span className="inline-flex shrink-0 items-center gap-1.5 font-mono tabular-nums">
            <DownloadSimpleIcon className="size-3.5" />
            {plugin.downloadCount.toLocaleString()} {t.plugins.downloads}
          </span>
        </CardFooter>
      </Card>
    </Link>
  )
}
