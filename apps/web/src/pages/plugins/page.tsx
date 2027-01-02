import { ArrowCounterClockwiseIcon } from "@phosphor-icons/react/dist/icons/ArrowCounterClockwise"
import { CodeIcon } from "@phosphor-icons/react/dist/icons/Code"
import { FileCodeIcon } from "@phosphor-icons/react/dist/icons/FileCode"
import { PackageIcon } from "@phosphor-icons/react/dist/icons/Package"
import { UploadSimpleIcon } from "@phosphor-icons/react/dist/icons/UploadSimple"
import { Link } from "@tanstack/react-router"
import { useCallback, useMemo, ViewTransition } from "react"
import { useTranslation } from "react-i18next"

import { PageTransition } from "@/components/common/motion/page-transition"
import { Button } from "@/components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { pluginHubActions } from "@/stores/plugins"
import type { PluginCapability, PluginRiskLevel, PluginRuntime, RegistryPluginSummary } from "@adm/plugin-contract"

import { PluginCard } from "./card"
import { PluginSearchForm } from "./search-form"

export interface PluginHubSearchParams {
  q?: string
  runtime?: PluginRuntime
  capability?: PluginCapability
  risk?: PluginRiskLevel
  sort?: "downloads" | "updated" | "name"
}

interface PluginHubPageProps {
  plugins: RegistryPluginSummary[]
  search: PluginHubSearchParams
  onUpdateSearch: (patch: Partial<PluginHubSearchParams>) => void
  onResetFilters: () => void
}

export function PluginHubPage({ plugins, search, onUpdateSearch, onResetFilters }: PluginHubPageProps) {
  const { t } = useTranslation("plugins")

  const runtimeItems = useMemo(
    () => [
      { label: t("allRuntimes"), value: "all" },
      { label: "Declarative JSON", value: "declarative" },
      { label: "JS Sandbox", value: "js" },
      { label: "TS (oxc + boa)", value: "ts" },
      { label: "Wasm WIT", value: "wasm" },
      { label: "Sidecar (JSON-RPC)", value: "sidecar" },
    ],
    [t],
  )

  const capabilityItems = useMemo(
    () => [
      { label: t("allCapabilities"), value: "all" },
      { label: "capture", value: "capture" },
      { label: "resolve_url", value: "resolve_url" },
      { label: "download_hooks", value: "download_hooks" },
      { label: "transfer_executor", value: "transfer_executor" },
      { label: "subtitle_provider", value: "subtitle_provider" },
      { label: "publish", value: "publish" },
      { label: "ui", value: "ui" },
    ],
    [t],
  )

  const riskItems = useMemo(
    () => [
      { label: t("allRisks"), value: "all" },
      { label: t("safeOnly"), value: "safe" },
      { label: t("reviewOnly"), value: "review_required" },
    ],
    [t],
  )

  const sortItems = useMemo(
    () => [
      { label: t("sortDownloads"), value: "downloads" },
      { label: t("sortUpdated"), value: "updated" },
      { label: t("sortName"), value: "name" },
    ],
    [t],
  )

  const handleSubmitQuery = useCallback(
    (q: string | undefined) => {
      onUpdateSearch({ q })
    },
    [onUpdateSearch],
  )

  function handleReset() {
    pluginHubActions.setQueryDraft(null)
    onResetFilters()
  }

  const hasActiveFilters = Boolean(search.q || search.runtime || search.capability || search.risk || search.sort)

  return (
    <PageTransition mode="directional">
      <div className="flex flex-col gap-8 py-[clamp(2.5rem,1.5rem+2.5vw,4rem)]">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div className="flex flex-col gap-2">
            <h1 className="font-display text-(length:--text-page) leading-tight font-semibold tracking-tight">
              {t("title")}
            </h1>
            <p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">{t("subtitle")}</p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              render={<a href="/api/v1/registry.json" target="_blank" rel="noreferrer" />}
              nativeButton={false}
            >
              <FileCodeIcon data-icon="inline-start" />
              {t("registryApi")}
            </Button>
            <Button
              variant="outline"
              size="sm"
              render={<a href="/schemas/plugin/manifest.schema.json" target="_blank" rel="noreferrer" />}
              nativeButton={false}
            >
              <CodeIcon data-icon="inline-start" />
              {t("schemaUrl")}
            </Button>
            <Button size="sm" render={<Link to="/submit" />} nativeButton={false}>
              <UploadSimpleIcon data-icon="inline-start" />
              {t("submitCta")}
            </Button>
          </div>
        </div>

        <Card>
          <CardContent className="flex flex-col gap-3 pbs-4">
            <PluginSearchForm committedQuery={search.q} onSubmitQuery={handleSubmitQuery} />

            <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,14rem),1fr))] gap-2.5">
              <Select
                items={runtimeItems}
                value={search.runtime ?? "all"}
                onValueChange={(value) =>
                  onUpdateSearch({
                    runtime: value === "all" || !value ? undefined : (value as PluginRuntime),
                  })
                }
              >
                <SelectTrigger className="w-full" aria-label="Filter by runtime">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    {runtimeItems.map((item) => (
                      <SelectItem key={item.value} value={item.value}>
                        {item.label}
                      </SelectItem>
                    ))}
                  </SelectGroup>
                </SelectContent>
              </Select>

              <Select
                items={capabilityItems}
                value={search.capability ?? "all"}
                onValueChange={(value) =>
                  onUpdateSearch({
                    capability: value === "all" || !value ? undefined : (value as PluginCapability),
                  })
                }
              >
                <SelectTrigger className="w-full" aria-label="Filter by capability">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    {capabilityItems.map((item) => (
                      <SelectItem key={item.value} value={item.value}>
                        {item.label}
                      </SelectItem>
                    ))}
                  </SelectGroup>
                </SelectContent>
              </Select>

              <Select
                items={riskItems}
                value={search.risk ?? "all"}
                onValueChange={(value) =>
                  onUpdateSearch({
                    risk: value === "all" || !value ? undefined : (value as PluginRiskLevel),
                  })
                }
              >
                <SelectTrigger className="w-full" aria-label="Filter by permission level">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    {riskItems.map((item) => (
                      <SelectItem key={item.value} value={item.value}>
                        {item.label}
                      </SelectItem>
                    ))}
                  </SelectGroup>
                </SelectContent>
              </Select>

              <Select
                items={sortItems}
                value={search.sort ?? "downloads"}
                onValueChange={(value) =>
                  onUpdateSearch({
                    sort: (value || "downloads") as "downloads" | "updated" | "name",
                  })
                }
              >
                <SelectTrigger className="w-full" aria-label="Sort plugins">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    {sortItems.map((item) => (
                      <SelectItem key={item.value} value={item.value}>
                        {item.label}
                      </SelectItem>
                    ))}
                  </SelectGroup>
                </SelectContent>
              </Select>
            </div>

            <div className="flex items-center justify-between pbs-1 text-xs text-muted-foreground">
              <span>{t("totalFound", { count: plugins.length })}</span>
              {hasActiveFilters ? (
                <Button variant="link" size="xs" onClick={handleReset}>
                  <ArrowCounterClockwiseIcon data-icon="inline-start" />
                  {t("resetFilters")}
                </Button>
              ) : null}
            </div>
          </CardContent>
        </Card>

        {plugins.length > 0 ? (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,26rem),1fr))] gap-4">
            {plugins.map((plugin) => (
              <ViewTransition key={plugin.id}>
                <div className="h-full">
                  <PluginCard plugin={plugin} />
                </div>
              </ViewTransition>
            ))}
          </div>
        ) : (
          <Empty className="border border-dashed py-16">
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <PackageIcon weight="duotone" />
              </EmptyMedia>
              <EmptyTitle>{t("emptyTitle")}</EmptyTitle>
              <EmptyDescription>{t("emptyDesc")}</EmptyDescription>
            </EmptyHeader>
            <EmptyContent>
              <Button variant="outline" onClick={handleReset}>
                <ArrowCounterClockwiseIcon data-icon="inline-start" />
                {t("resetFilters")}
              </Button>
            </EmptyContent>
          </Empty>
        )}
      </div>
    </PageTransition>
  )
}
