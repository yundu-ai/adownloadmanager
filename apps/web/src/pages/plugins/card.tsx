import { ArrowUpRightIcon } from "@phosphor-icons/react/dist/icons/ArrowUpRight"
import { DownloadSimpleIcon } from "@phosphor-icons/react/dist/icons/DownloadSimple"
import { SealCheckIcon } from "@phosphor-icons/react/dist/icons/SealCheck"
import { ViewTransition } from "react"
import { useTranslation } from "react-i18next"

import type { RegistryPluginSummary } from "@adm/plugin-contract"

import { TransitionLink } from "@/components/common/motion/transition-link"
import { RiskBadge, RuntimeBadge } from "@/components/common/plugins/permission-badges"
import { Badge } from "@/components/ui/badge"
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "@/components/ui/card"

interface PluginCardProps {
  plugin: RegistryPluginSummary
}

export function PluginCard({ plugin }: PluginCardProps) {
  const { t } = useTranslation("plugins")

  return (
    <TransitionLink
      to="/plugins/$pluginId"
      params={{ pluginId: plugin.id }}
      transitionType="nav-forward"
      className="group block h-full no-underline active:scale-[0.99] motion-safe:transition-transform motion-safe:duration-150 motion-safe:ease-[var(--ease-out)]"
    >
      <Card className="flex h-full flex-col justify-between motion-safe:transition-[box-shadow,border-color] motion-safe:duration-150 group-hover:ring-primary/60">
        <CardHeader className="flex flex-col gap-2">
          <div className="flex items-start justify-between gap-2">
            <div className="flex min-w-0 flex-col gap-1">
              <div className="flex items-center gap-2">
                <ViewTransition name={`plugin-title-${plugin.id}`} share="text-morph" default="none">
                  <CardTitle className="truncate text-base group-hover:text-primary">{plugin.name}</CardTitle>
                </ViewTransition>
                {plugin.isOfficial ? (
                  <Badge variant="default" className="shrink-0">
                    <SealCheckIcon data-icon="inline-start" weight="fill" />
                    {t("officialBadge")}
                  </Badge>
                ) : null}
              </div>
              <CardDescription className="truncate font-mono text-xs">
                {plugin.id} · v{plugin.latestVersion}
              </CardDescription>
            </div>
            <ArrowUpRightIcon className="size-4 shrink-0 text-muted-foreground motion-safe:transition-[transform,color] motion-safe:duration-150 group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-primary" />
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

        <CardFooter className="flex items-center justify-between pbs-3 text-xs text-muted-foreground">
          <span className="truncate">{plugin.author}</span>
          <span className="inline-flex shrink-0 items-center gap-1.5 font-mono tabular-nums">
            <DownloadSimpleIcon className="size-3.5" />
            {plugin.downloadCount.toLocaleString()} {t("downloads")}
          </span>
        </CardFooter>
      </Card>
    </TransitionLink>
  )
}
