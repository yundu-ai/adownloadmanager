import {
  ArrowCounterClockwiseIcon,
  CodeIcon,
  FileCodeIcon,
  MagnifyingGlassIcon,
  PackageIcon,
  UploadSimpleIcon,
} from "@phosphor-icons/react"
import { createFileRoute, Link, useNavigate } from "@tanstack/react-router"
import { useRef, useState } from "react"
import { z } from "zod"

import type { PluginCapability, PluginRiskLevel, PluginRuntime } from "@adm/plugin-contract"

import { PluginCard } from "../../components/plugins/PluginCard"
import { Button } from "../../components/ui/button"
import { Card, CardContent } from "../../components/ui/card"
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "../../components/ui/empty"
import { InputGroup, InputGroupAddon, InputGroupInput } from "../../components/ui/input-group"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "../../components/ui/select"
import { ensureGsapRegistered, gsap, useGSAP } from "../../lib/gsap"
import { useI18n } from "../../lib/i18n/context"
import { listPluginsFn } from "../../lib/server/fns"

const pluginSearchSchema = z.object({
  q: z.string().optional().catch(undefined),
  runtime: z.enum(["declarative", "js", "ts", "wasm"]).optional().catch(undefined),
  capability: z.enum(["capture", "resolve_url", "download_hooks", "publish", "ui"]).optional().catch(undefined),
  risk: z.enum(["safe", "review_required"]).optional().catch(undefined),
  sort: z.enum(["downloads", "updated", "name"]).optional().catch(undefined),
})

export type PluginSearchParams = z.infer<typeof pluginSearchSchema>

export const Route = createFileRoute("/plugins/")({
  validateSearch: (search) => pluginSearchSchema.parse(search),
  loaderDeps: ({ search }) => search,
  loader: async ({ deps }) => {
    const plugins = await listPluginsFn({ data: deps })
    return { plugins }
  },
  head: () => ({
    meta: [
      { title: "ADM Plugin Hub — Verified Declarative, JS/TS & Wasm Plugins" },
      {
        name: "description",
        content:
          "Browse ADM plugins validated against JSON Schema Draft 2020-12 with explicit permission declarations and SHA-256 checksums.",
      },
    ],
  }),
  component: PluginHubPage,
})

function PluginHubPage() {
  const { plugins } = Route.useLoaderData()
  const search = Route.useSearch()
  const navigate = useNavigate({ from: Route.fullPath })
  const { t } = useI18n()
  const gridRef = useRef<HTMLDivElement>(null)
  const [queryDraft, setQueryDraft] = useState<string | null>(null)
  const queryInput = queryDraft ?? search.q ?? ""
  const pluginKey = plugins.map((p) => p.id).join(",")

  useGSAP(
    () => {
      ensureGsapRegistered()
      const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
      if (reduced) {
        return
      }
      gsap.fromTo(
        "[data-plugin-card]",
        { autoAlpha: 0, y: 14 },
        {
          autoAlpha: 1,
          y: 0,
          duration: 0.42,
          stagger: 0.055,
          ease: "power2.out",
          overwrite: "auto",
        },
      )
    },
    { scope: gridRef, dependencies: [pluginKey] },
  )

  const runtimeItems = [
    { label: t.plugins.allRuntimes, value: "all" },
    { label: "Declarative JSON", value: "declarative" },
    { label: "JS Sandbox", value: "js" },
    { label: "TS (oxc + boa)", value: "ts" },
    { label: "Wasm WIT", value: "wasm" },
  ]

  const capabilityItems = [
    { label: t.plugins.allCapabilities, value: "all" },
    { label: "capture", value: "capture" },
    { label: "resolve_url", value: "resolve_url" },
    { label: "download_hooks", value: "download_hooks" },
    { label: "publish", value: "publish" },
    { label: "ui", value: "ui" },
  ]

  const riskItems = [
    { label: t.plugins.allRisks, value: "all" },
    { label: t.plugins.safeOnly, value: "safe" },
    { label: t.plugins.reviewOnly, value: "review_required" },
  ]

  const sortItems = [
    { label: t.plugins.sortDownloads, value: "downloads" },
    { label: t.plugins.sortUpdated, value: "updated" },
    { label: t.plugins.sortName, value: "name" },
  ]

  function updateSearch(patch: Partial<PluginSearchParams>) {
    void navigate({
      search: (prev) => {
        const next: PluginSearchParams = { ...prev, ...patch }
        if (!next.q) {
          delete next.q
        }
        if (!next.runtime) {
          delete next.runtime
        }
        if (!next.capability) {
          delete next.capability
        }
        if (!next.risk) {
          delete next.risk
        }
        if (!next.sort || next.sort === "downloads") {
          delete next.sort
        }
        return next
      },
    })
  }

  function handleSearchSubmit(event: React.FormEvent) {
    event.preventDefault()
    const trimmed = queryInput.trim() || undefined
    setQueryDraft(null)
    updateSearch({ q: trimmed })
  }

  function resetAllFilters() {
    setQueryDraft(null)
    void navigate({ search: {} })
  }

  const hasActiveFilters = Boolean(search.q || search.runtime || search.capability || search.risk || search.sort)

  return (
    <div className="arch-frame mx-auto flex max-w-[1320px] flex-col gap-8 px-6 py-14 sm:px-10">
      <div className="flex flex-col justify-between gap-4 sm:flex-row sm:items-end">
        <div className="flex flex-col gap-2">
          <h1 className="text-3xl font-semibold tracking-tight">{t.plugins.title}</h1>
          <p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">{t.plugins.subtitle}</p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            render={<a href="/api/v1/registry.json" target="_blank" rel="noreferrer" />}
            nativeButton={false}
          >
            <FileCodeIcon data-icon="inline-start" />
            {t.plugins.registryApi}
          </Button>
          <Button
            variant="outline"
            size="sm"
            render={<a href="/schemas/plugin/manifest.schema.json" target="_blank" rel="noreferrer" />}
            nativeButton={false}
          >
            <CodeIcon data-icon="inline-start" />
            {t.plugins.schemaUrl}
          </Button>
          <Button size="sm" render={<Link to="/submit" />} nativeButton={false}>
            <UploadSimpleIcon data-icon="inline-start" />
            {t.plugins.submitCta}
          </Button>
        </div>
      </div>

      <Card>
        <CardContent className="flex flex-col gap-3 pt-4">
          <form onSubmit={handleSearchSubmit} className="flex flex-col gap-2.5 sm:flex-row">
            <InputGroup className="flex-1">
              <InputGroupAddon align="inline-start">
                <MagnifyingGlassIcon />
              </InputGroupAddon>
              <InputGroupInput
                type="search"
                value={queryInput}
                onChange={(event) => setQueryDraft(event.target.value)}
                placeholder={t.plugins.searchPlaceholder}
              />
            </InputGroup>
            <Button type="submit">Search</Button>
          </form>

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
            <Select
              items={runtimeItems}
              value={search.runtime ?? "all"}
              onValueChange={(value) =>
                updateSearch({
                  runtime: value === "all" || !value ? undefined : (value as PluginRuntime),
                })
              }
            >
              <SelectTrigger className="w-full" aria-label="Filter by runtime">
                <SelectValue />
              </SelectTrigger>
              <SelectContent alignItemWithTrigger={false}>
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
                updateSearch({
                  capability: value === "all" || !value ? undefined : (value as PluginCapability),
                })
              }
            >
              <SelectTrigger className="w-full" aria-label="Filter by capability">
                <SelectValue />
              </SelectTrigger>
              <SelectContent alignItemWithTrigger={false}>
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
                updateSearch({
                  risk: value === "all" || !value ? undefined : (value as PluginRiskLevel),
                })
              }
            >
              <SelectTrigger className="w-full" aria-label="Filter by permission level">
                <SelectValue />
              </SelectTrigger>
              <SelectContent alignItemWithTrigger={false}>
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
                updateSearch({
                  sort: (value || "downloads") as "downloads" | "updated" | "name",
                })
              }
            >
              <SelectTrigger className="w-full" aria-label="Sort plugins">
                <SelectValue />
              </SelectTrigger>
              <SelectContent alignItemWithTrigger={false}>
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

          <div className="flex items-center justify-between pt-1 text-xs text-muted-foreground">
            <span>{t.plugins.totalFound.replace("{count}", String(plugins.length))}</span>
            {hasActiveFilters ? (
              <Button variant="link" size="xs" onClick={resetAllFilters}>
                <ArrowCounterClockwiseIcon data-icon="inline-start" />
                {t.plugins.resetFilters}
              </Button>
            ) : null}
          </div>
        </CardContent>
      </Card>

      {plugins.length > 0 ? (
        <div ref={gridRef} className="grid gap-4 sm:grid-cols-2">
          {plugins.map((plugin) => (
            <div key={plugin.id} data-plugin-card="" className="gsap-will-transform h-full">
              <PluginCard plugin={plugin} />
            </div>
          ))}
        </div>
      ) : (
        <Empty className="border border-dashed py-16">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <PackageIcon weight="duotone" />
            </EmptyMedia>
            <EmptyTitle>{t.plugins.emptyTitle}</EmptyTitle>
            <EmptyDescription>{t.plugins.emptyDesc}</EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button variant="outline" onClick={resetAllFilters}>
              <ArrowCounterClockwiseIcon data-icon="inline-start" />
              {t.plugins.resetFilters}
            </Button>
          </EmptyContent>
        </Empty>
      )}
    </div>
  )
}
