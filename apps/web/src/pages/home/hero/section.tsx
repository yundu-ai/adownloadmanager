import { ArrowRightIcon } from "@phosphor-icons/react/dist/icons/ArrowRight"
import { Link } from "@tanstack/react-router"
import { useRef } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { ensureGsapRegistered, gsap, useGSAP } from "@/lib/gsap"

const HERO_TASKS = [
  { name: "linux-6.12-arm64.tar.xz", pct: "96%", sub: "cdn.kernel.org · 8 conn", active: true },
  { name: "Studio Talk - 2026.mp4", pct: "82%", sub: "HLS AES-128 · ts_to_mp4", active: false },
  { name: "4k-review-master.mp4", pct: "68%", sub: "DASH fMP4 · 0 FFmpeg", active: false },
] as const

const HERO_LANES = [
  { label: "W1", basis: "basis-[25%]", tone: "bg-status-ok", steal: false },
  { label: "W2", basis: "basis-[25%]", tone: "bg-status-ok", steal: false },
  { label: "W3", basis: "basis-[16%]", tone: "bg-status-warn", steal: false },
  { label: "W1*", basis: "basis-[14%]", tone: "bg-status-steal", steal: true },
  { label: "W4", basis: "basis-[20%]", tone: "bg-status-ok", steal: false },
] as const

export function HeroSection() {
  const { t } = useTranslation(["home", "common"])
  const heroRef = useRef<HTMLElement>(null)

  useGSAP(
    () => {
      ensureGsapRegistered()
      const mm = gsap.matchMedia()

      mm.add("(prefers-reduced-motion: no-preference)", () => {
        // 1. Crisp orchestrated hero entrance on load
        const intro = gsap.timeline({ defaults: { ease: "power3.out" } })
        intro
          .from("[data-hero-pill]", { y: 18, opacity: 0, duration: 0.45 })
          .from("[data-hero-h1]", { y: 30, opacity: 0, duration: 0.6 }, "-=0.25")
          .from("[data-hero-lead]", { y: 20, opacity: 0, duration: 0.5 }, "-=0.35")
          .from("[data-hero-actions]", { y: 16, opacity: 0, duration: 0.45 }, "-=0.3")
          .from("[data-hero-window]", { y: 48, scale: 0.94, opacity: 0, duration: 0.75, ease: "power2.out" }, "-=0.35")
          .from("[data-hero-lane]", { scaleX: 0, transformOrigin: "0% 50%", duration: 0.5, stagger: 0.06 }, "-=0.4")

        // 2. Live telemetry shimmer across the active download lanes & cursor
        gsap.fromTo(
          "[data-hero-shimmer]",
          { xPercent: -120 },
          { xPercent: 320, duration: 2.2, repeat: -1, repeatDelay: 0.8, ease: "power2.inOut" },
        )
        gsap.to("[data-hero-dot]", { opacity: 0.25, duration: 0.9, repeat: -1, yoyo: true, ease: "sine.inOut" })
        gsap.to("[data-hero-caret]", { opacity: 0, duration: 0.55, repeat: -1, yoyo: true, ease: "steps(1)" })
      })

      return () => mm.revert()
    },
    { scope: heroRef },
  )

  return (
    <section
      ref={heroRef}
      aria-labelledby="hero-h"
      className="flex min-h-[min(84svh,54rem)] flex-col items-center justify-center gap-10 py-[clamp(3rem,2rem+4vw,5.5rem)]"
    >
      <div data-hero-copy="" className="flex max-w-3xl flex-col items-center gap-5 text-center will-change-transform">
        <Link
          data-hero-pill=""
          to="/docs/$slug"
          params={{ slug: "changelog" }}
          className="group inline-flex items-center"
        >
          <Badge
            variant="outline"
            className="h-7 gap-2 border-border bg-card/70 px-3 font-mono text-xs group-hover:border-primary/50"
          >
            <span className="text-primary">{t("home:pillVersion")}</span>
            <span className="text-muted-foreground">{t("home:pillNote")}</span>
          </Badge>
        </Link>

        <h1
          id="hero-h"
          data-hero-h1=""
          className="max-w-3xl font-display text-[length:var(--text-hero)] leading-[1.06] font-semibold tracking-[-0.035em] text-foreground"
        >
          {t("home:h1")}
        </h1>

        <p
          data-hero-lead=""
          className="max-w-2xl text-[clamp(1rem,0.92rem+0.35vw,1.125rem)] leading-relaxed text-muted-foreground"
        >
          {t("home:lead")}
        </p>

        <div data-hero-actions="" className="flex flex-wrap items-center justify-center gap-3 pbs-1">
          <Button size="lg" className="h-11 px-5" render={<Link to="/download" />} nativeButton={false}>
            {t("common:nav.primaryAction")}
            <ArrowRightIcon data-icon="inline-end" />
          </Button>
          <Button
            size="lg"
            variant="outline"
            className="h-11 px-5"
            render={<a href="#workbench" />}
            nativeButton={false}
          >
            {t("home:heroSecondaryAction")}
          </Button>
        </div>
      </div>

      <div
        data-hero-window=""
        role="img"
        aria-label="ADM desktop window running 8 work-stealing connections for linux-6.12-arm64.tar.xz"
        className="w-full max-w-4xl overflow-clip rounded-2xl border border-border bg-[radial-gradient(90%_80%_at_18%_12%,color-mix(in_oklch,var(--primary)_18%,transparent)_0%,transparent_64%),radial-gradient(80%_70%_at_84%_86%,color-mix(in_oklch,var(--status-ok)_18%,transparent)_0%,transparent_68%),var(--card)] p-[clamp(0.875rem,0.5rem+1.5vw,1.75rem)] shadow-2xl will-change-transform"
      >
        <div className="overflow-clip rounded-xl border border-terminal-border bg-terminal text-terminal-foreground shadow-xl">
          <div className="flex flex-wrap items-center gap-2.5 border-be border-terminal-border bg-background/70 px-3.5 py-2.5 text-xs text-terminal-muted">
            <span className="inline-flex gap-1.5" aria-hidden="true">
              <i className="block size-2.5 rounded-full bg-foreground/20" />
              <i className="block size-2.5 rounded-full bg-foreground/20" />
              <i className="block size-2.5 rounded-full bg-foreground/20" />
            </span>
            <span className="font-mono">
              <strong className="font-medium text-foreground">adm-desktop</strong> · ws://127.0.0.1:17890
            </span>
            <span className="ms-auto inline-flex items-center gap-1.5 font-mono text-primary tabular-nums">
              <i data-hero-dot="" className="block size-1.5 rounded-full bg-primary" aria-hidden="true" />8 conn · 54.5
              MB/s
            </span>
          </div>

          <div className="flex flex-wrap">
            <div className="flex grow basis-64 flex-col gap-1 border-be border-terminal-border p-2.5 sm:border-e sm:border-be-0">
              {HERO_TASKS.map((task) => (
                <div
                  key={task.name}
                  className={
                    task.active
                      ? "grid grid-cols-[minmax(0,1fr)_auto] gap-x-2 rounded-md bg-primary/12 px-2.5 py-2"
                      : "grid grid-cols-[minmax(0,1fr)_auto] gap-x-2 rounded-md px-2.5 py-2"
                  }
                >
                  <span className="truncate text-xs font-medium text-foreground">{task.name}</span>
                  <time className="font-mono text-xs text-primary tabular-nums">{task.pct}</time>
                  <span className="col-span-full truncate font-mono text-[11px] text-terminal-muted">{task.sub}</span>
                </div>
              ))}
            </div>

            <div className="flex grow-[999] basis-0 flex-col gap-3 p-4 [min-inline-size:min(100%,56%)]">
              <div className="flex items-center gap-1 rounded-md border border-terminal-border bg-foreground/5 px-3 py-2 font-mono text-xs text-terminal-foreground">
                <span>$ adm probe -&gt; 206 Partial Content (ETag verified)</span>
                <span data-hero-caret="" className="inline-block h-3.5 w-1.5 bg-primary" aria-hidden="true" />
              </div>

              <div
                className="relative flex h-7 overflow-clip rounded-md border border-terminal-border bg-background font-mono text-xs font-semibold text-primary-foreground"
                aria-hidden="true"
              >
                {HERO_LANES.map((lane) => (
                  <span
                    key={lane.label}
                    data-hero-lane=""
                    className={`${lane.basis} ${lane.tone} flex items-center justify-center border-e border-terminal last:border-e-0`}
                  >
                    {lane.label}
                  </span>
                ))}
                <span
                  data-hero-shimmer=""
                  className="pointer-events-none absolute inset-y-0 inset-s-0 w-1/3 bg-[linear-gradient(90deg,transparent,rgba(255,255,255,0.42),transparent)] will-change-transform"
                />
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-xs text-terminal-muted">
                <span>
                  <strong className="font-medium text-foreground">W1 bisected W3 tail</strong> at 65.5% (4 KiB boundary)
                </span>
                <span>atomic .adm.json saved</span>
              </div>

              <div className="flex flex-wrap gap-2 pbs-1">
                <span className="inline-flex h-7 items-center rounded-md bg-primary px-2.5 font-mono text-xs font-medium text-primary-foreground">
                  Inspect segments
                </span>
                <span className="inline-flex h-7 items-center rounded-md border border-terminal-border px-2.5 font-mono text-xs text-terminal-muted">
                  Pause
                </span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  )
}
