import { ArrowUpRightIcon } from "@phosphor-icons/react"
import { createFileRoute, Link } from "@tanstack/react-router"
import { useRef } from "react"

import { DesktopWorkbench } from "../components/home/DesktopWorkbench"
import { DitherWaveCanvas } from "../components/home/DitherWaveCanvas"
import { DownloadCardsBand } from "../components/home/DownloadCardsBand"
import { FaqAccordion } from "../components/home/FaqAccordion"
import { PinnedPipelineStory } from "../components/home/PinnedPipelineStory"
import { PluginRowsShowcase } from "../components/home/PluginRowsShowcase"
import { Button } from "../components/ui/button"
import { ensureGsapRegistered, gsap, ScrollTrigger, SplitText, useGSAP } from "../lib/gsap"
import { useI18n } from "../lib/i18n/context"
import { listPluginsFn } from "../lib/server/fns"

export const Route = createFileRoute("/")({
  loader: async () => {
    const featuredPlugins = await listPluginsFn({ data: { sort: "downloads" } })
    return { featuredPlugins: featuredPlugins.slice(0, 4) }
  },
  component: HomePage,
})

function HomePage() {
  const { featuredPlugins } = Route.useLoaderData()
  const { locale, t } = useI18n()
  const pageRef = useRef<HTMLDivElement>(null)

  // Orchestrated Hero Entrance via GSAP SplitText + Timeline (respects prefers-reduced-motion)
  useGSAP(
    () => {
      ensureGsapRegistered()
      const mm = gsap.matchMedia()
      mm.add(
        {
          reduceMotion: "(prefers-reduced-motion: reduce)",
          standard: "(prefers-reduced-motion: no-preference)",
        },
        (context) => {
          if (context.conditions?.reduceMotion) {
            return
          }

          const heading = pageRef.current?.querySelector<HTMLElement>("[data-hero-h1]")
          const split = heading
            ? SplitText.create(heading, {
                type: "lines",
                mask: "lines",
                autoSplit: true,
                onSplit(self) {
                  return gsap.from(self.lines, {
                    yPercent: 105,
                    autoAlpha: 0,
                    duration: 0.78,
                    stagger: 0.09,
                    ease: "power3.out",
                  })
                },
              })
            : null

          const tl = gsap.timeline({ defaults: { ease: "power3.out" } })
          tl.from("[data-hero-badge]", { y: 10, autoAlpha: 0, duration: 0.45 }, 0)
            .from("[data-hero-sub]", { y: 14, autoAlpha: 0, duration: 0.55 }, 0.2)
            .from("[data-hero-actions]", { y: 12, autoAlpha: 0, duration: 0.5 }, 0.28)

          void document.fonts?.ready.then(() => {
            ScrollTrigger.refresh()
          })

          return () => {
            split?.revert()
          }
        },
        pageRef,
      )
      return () => mm.revert()
    },
    { scope: pageRef, dependencies: [locale], revertOnUpdate: true },
  )

  const pillars =
    locale === "zh-CN"
      ? [
          {
            chip: "adm-core",
            title: "动态分段窃取",
            desc: "4 KiB 页对齐二分接管慢速长尾，原子 .adm.json 断点续传。",
          },
          {
            chip: "adm-media",
            title: "纯 Rust 封装",
            desc: "内置 HLS AES-128 与 MPEG-DASH 无损转 MP4，零 FFmpeg 依赖。",
          },
          {
            chip: "adm-plugin",
            title: "双轨沙箱生态",
            desc: "MV3 纯声明规则 + oxc/boa 与 wasmtime WIT 权限网关。",
          },
        ]
      : [
          {
            chip: "adm-core",
            title: "Work-stealing",
            desc: "4 KiB page-aligned bisection with atomic .adm.json checkpoints.",
          },
          {
            chip: "adm-media",
            title: "Lossless remux",
            desc: "Native HLS AES-128 and MPEG-DASH to MP4 with zero FFmpeg.",
          },
          {
            chip: "adm-plugin",
            title: "Sandboxed plugins",
            desc: "Declarative MV3 capture paired with oxc/boa and wasmtime WIT.",
          },
        ]

  return (
    <div ref={pageRef} className="flex flex-col">
      {/* Screen 1: Monochrome Architectural Hero with Bayer Dither Wave Field */}
      <section aria-labelledby="hero-h" className="relative overflow-hidden">
        <div className="pointer-events-none absolute inset-0">
          <DitherWaveCanvas variant="hero" />
        </div>

        <div className="arch-frame relative z-10 mx-auto flex min-h-[calc(100svh-3.75rem)] max-w-[1320px] flex-col justify-between">
          {/* Upper hero canvas */}
          <div className="flex flex-1 flex-col justify-between gap-16 px-6 pt-10 pb-12 sm:px-10 sm:pt-12 sm:pb-16">
            {/* Top release chip */}
            <div data-hero-badge="" className="flex items-center gap-3">
              <span className="bg-foreground px-2.5 py-1 font-mono text-xs font-medium text-background">
                Pure Rust
              </span>
              <Link
                to="/docs/$slug"
                params={{ slug: "changelog" }}
                className="inline-flex items-center gap-1 font-mono text-xs text-muted-foreground transition-colors hover:text-foreground no-underline"
              >
                <span>v0.1.0 · 9 crates</span>
                <ArrowUpRightIcon className="size-3" />
              </Link>
            </div>

            {/* Monumental headline + bottom split lead & rectangular actions */}
            <div className="flex flex-col gap-10">
              <h1
                id="hero-h"
                data-hero-h1=""
                className="max-w-5xl text-[clamp(2.75rem,7.2vw,6.4rem)] leading-[0.98] font-medium tracking-[-0.055em] text-foreground"
              >
                {locale === "zh-CN" ? (
                  <>
                    专为速度而生的
                    <br />
                    纯 Rust 下载引擎。
                  </>
                ) : (
                  <>
                    A pure-Rust engine
                    <br />
                    for every download.
                  </>
                )}
              </h1>

              <div className="flex flex-col justify-between gap-8 lg:flex-row lg:items-end">
                <p
                  data-hero-sub=""
                  className="gsap-will-transform max-w-md text-base leading-relaxed text-muted-foreground"
                >
                  {t.home.lead}
                </p>

                <div
                  data-hero-actions=""
                  className="gsap-will-transform flex flex-wrap items-center gap-3"
                >
                  <Button
                    size="lg"
                    className="h-12 rounded-xs px-7 text-sm font-medium"
                    render={<Link to="/download" />}
                    nativeButton={false}
                  >
                    {t.nav.primaryAction}
                  </Button>
                  <Button
                    variant="outline"
                    size="lg"
                    className="h-12 rounded-xs bg-background/80 px-7 text-sm font-medium backdrop-blur-xs"
                    render={<Link to="/plugins" />}
                    nativeButton={false}
                  >
                    {t.home.hubLink}
                  </Button>
                </div>
              </div>
            </div>
          </div>

          {/* Bottom 4-column architectural telemetry bar */}
          <div className="arch-crosshair grid grid-cols-2 border-t border-border bg-background/90 backdrop-blur-xs lg:grid-cols-4">
            {[
              { label: locale === "zh-CN" ? "版本" : "Version", value: "0.1.0" },
              {
                label: locale === "zh-CN" ? "平台" : "Platforms",
                value: "macOS, Windows, Linux",
              },
              { label: locale === "zh-CN" ? "许可" : "License", value: "MIT" },
              {
                label: locale === "zh-CN" ? "核心架构" : "Architecture",
                value: "9 Rust Crates · 0 FFmpeg",
              },
            ].map((item, idx) => (
              <div
                key={item.label}
                className={`flex flex-col gap-1.5 px-6 py-5 sm:px-10 ${
                  idx > 0 ? "border-l border-border" : ""
                } ${idx >= 2 ? "border-t border-border lg:border-t-0" : ""}`}
              >
                <span className="text-xs text-muted-foreground">{item.label}</span>
                <span className="font-mono text-sm font-medium text-foreground tabular-nums">
                  {item.value}
                </span>
              </div>
            ))}
          </div>
        </div>
      </section>

      {/* Screen 2: GSAP ScrollTrigger Pinned 5-Act Pipeline Story */}
      <PinnedPipelineStory />

      {/* Screen 3: 3-Pillar Architecture Cards + Live Interactive ADM Desktop Workbench */}
      <section id="workbench" className="relative overflow-hidden border-t border-border">
        <div className="pointer-events-none absolute inset-x-0 top-0 h-[440px] opacity-65">
          <DitherWaveCanvas variant="band" />
        </div>

        <div className="arch-frame arch-crosshair relative z-10 mx-auto flex max-w-[1320px] flex-col gap-12 px-6 py-24 sm:px-10 sm:py-28">
          <h2 className="max-w-2xl text-4xl leading-[1.02] font-medium tracking-[-0.045em] text-foreground sm:text-6xl">
            {locale === "zh-CN" ? (
              <>
                为每一次高速传输
                <br />
                提供透明可控的工作台
              </>
            ) : (
              <>
                Built for work
                <br />
                you can inspect
              </>
            )}
          </h2>

          {/* 3 crisp monochrome pillar cards */}
          <div className="grid gap-4 lg:grid-cols-3">
            {pillars.map((pillar) => (
              <div
                key={pillar.chip}
                className="flex flex-col gap-6 rounded-md border border-border bg-card/90 p-6 backdrop-blur-xs"
              >
                <div>
                  <span className="rounded-xs border border-border px-2 py-1 font-mono text-xs text-muted-foreground">
                    {pillar.chip}
                  </span>
                </div>
                <div className="flex flex-col gap-2">
                  <h3 className="text-2xl font-medium tracking-tight text-foreground">
                    {pillar.title}
                  </h3>
                  <p className="text-sm leading-relaxed text-muted-foreground">{pillar.desc}</p>
                </div>
              </div>
            ))}
          </div>

          {/* Full-width interactive ADM Desktop Workbench (GSAP Flip work-stealing) */}
          <DesktopWorkbench />
        </div>
      </section>

      {/* Screen 4: Monumental Typographic Plugin Directory (Live Cloudflare D1) */}
      <PluginRowsShowcase plugins={featuredPlugins} />

      {/* Screen 5: Platform Download Band with Dither Wave Backdrop */}
      <DownloadCardsBand />

      {/* Screen 6: Minimal Expandable FAQ */}
      <FaqAccordion />
    </div>
  )
}
