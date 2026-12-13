import { ArrowRightIcon, CpuIcon, FileCodeIcon, FileJsIcon, FileTsIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"

import type { RegistryPluginSummary } from "@adm/plugin-contract"

import { useI18n } from "../../lib/i18n/context"

function RuntimeGlyph({ runtime }: { runtime: RegistryPluginSummary["runtime"] }) {
  if (runtime === "wasm") {
    return (
      <CpuIcon
        className="size-7 shrink-0 text-muted-foreground transition-colors group-hover:text-foreground sm:size-8"
        weight="duotone"
      />
    )
  }
  if (runtime === "ts") {
    return (
      <FileTsIcon
        className="size-7 shrink-0 text-muted-foreground transition-colors group-hover:text-foreground sm:size-8"
        weight="duotone"
      />
    )
  }
  if (runtime === "js") {
    return (
      <FileJsIcon
        className="size-7 shrink-0 text-muted-foreground transition-colors group-hover:text-foreground sm:size-8"
        weight="duotone"
      />
    )
  }
  return (
    <FileCodeIcon
      className="size-7 shrink-0 text-muted-foreground transition-colors group-hover:text-foreground sm:size-8"
      weight="duotone"
    />
  )
}

export function PluginRowsShowcase({ plugins }: { plugins: RegistryPluginSummary[] }) {
  const { locale, t } = useI18n()

  return (
    <section id="plugins-showcase" className="border-t border-border">
      <div className="arch-frame arch-crosshair mx-auto max-w-[1320px] px-6 py-24 sm:px-10 sm:py-32">
        {/* Top split headline matching monumental TasteCode directory rhythm */}
        <div className="flex flex-col justify-between gap-6 pb-14 lg:flex-row lg:items-end">
          <h2 className="text-4xl leading-[1.0] font-medium tracking-[-0.045em] text-foreground sm:text-7xl">
            {locale === "zh-CN" ? (
              <>
                四轨沙箱。
                <br />
                一切可审计。
              </>
            ) : (
              <>
                Four runtimes.
                <br />
                Fully auditable.
              </>
            )}
          </h2>
          <div className="flex flex-col items-start gap-3 lg:items-end">
            <p className="max-w-sm text-sm leading-relaxed text-muted-foreground lg:text-right">
              {locale === "zh-CN"
                ? "所有插件按 JSON Schema Draft 2020-12 校验，托管于 Cloudflare R2 与 D1。"
                : "Every package validates against JSON Schema Draft 2020-12 and ships from Cloudflare R2."}
            </p>
            <Link
              to="/plugins"
              className="inline-flex items-center gap-1.5 font-mono text-xs text-foreground underline underline-offset-4 hover:opacity-75"
            >
              <span>{t.home.hubLink}</span>
              <ArrowRightIcon className="size-3.5" />
            </Link>
          </div>
        </div>

        {/* Monumental typographic directory rows (live Cloudflare D1 plugins) */}
        <div className="group/list flex flex-col border-t border-border">
          {plugins.map((plugin) => (
            <Link
              key={plugin.id}
              to="/plugins/$pluginId"
              params={{ pluginId: plugin.id }}
              className="group flex flex-col justify-between gap-3 border-b border-border py-7 text-foreground no-underline transition-opacity duration-200 group-hover/list:opacity-45 hover:!opacity-100 sm:flex-row sm:items-center sm:py-9"
            >
              <div className="flex min-w-0 items-center gap-4 sm:gap-6">
                <RuntimeGlyph runtime={plugin.runtime} />
                <span className="truncate text-2xl font-medium tracking-[-0.035em] sm:text-5xl">{plugin.name}</span>
              </div>

              <div className="flex shrink-0 items-center gap-4 font-mono text-xs text-muted-foreground sm:text-sm">
                <span>
                  $ {plugin.id} · {plugin.runtime} · v{plugin.latestVersion}
                </span>
                <ArrowRightIcon className="size-4 text-muted-foreground transition-transform duration-150 group-hover:translate-x-1 group-hover:text-foreground" />
              </div>
            </Link>
          ))}
        </div>
      </div>
    </section>
  )
}
