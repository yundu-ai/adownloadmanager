import { ArrowRightIcon } from "@phosphor-icons/react/dist/icons/ArrowRight"
import { Link } from "@tanstack/react-router"
import { useEffect, useRef, useState, ViewTransition } from "react"
import { useTranslation } from "react-i18next"

import type { RegistryPluginSummary } from "@adm/plugin-contract"

import { TransitionLink } from "@/components/common/motion/transition-link"
import { ensureGsapRegistered, gsap, useGSAP } from "@/lib/gsap"

const HUB_SPOKES = [
  { label: "Chrome", icon: "/icons/chrome.svg", channel: "MV3 · Native" },
  { label: "Edge", icon: "/icons/microsoft-edge.svg", channel: "MV3 · Native" },
  { label: "Brave", icon: "/icons/brave.svg", channel: "MV3 · WS" },
  { label: "Opera", icon: "/icons/opera.svg", channel: "MV3 · WS" },
  { label: "Firefox", icon: "/icons/firefox.svg", channel: "WebExt · Native" },
  { label: "Workers", icon: "/icons/cloudflare-workers.svg", channel: "R2 + D1 Edge" },
] as const

function runtimeIconSrc(runtime: RegistryPluginSummary["runtime"]): string {
  if (runtime === "ts") return "/icons/typescript.svg"
  if (runtime === "js") return "/icons/javascript.svg"
  if (runtime === "wasm") return "/icons/webassembly.svg"
  return "/icons/json.svg"
}

export function PluginHubSection({ plugins }: { plugins: RegistryPluginSummary[] }) {
  const { t } = useTranslation("home")
  const sectionRef = useRef<HTMLElement>(null)
  const [pulseIndex, setPulseIndex] = useState(0)
  const [hoveredIndex, setHoveredIndex] = useState<number | null>(null)

  const activeIndex = hoveredIndex ?? pulseIndex
  const activeSpoke = HUB_SPOKES[activeIndex] ?? HUB_SPOKES[0]

  // Gentle cyclic heartbeat across the 6 extension targets (pauses while hovering a spoke)
  useEffect(() => {
    if (typeof window === "undefined") return
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return
    if (hoveredIndex !== null) return
    const id = window.setInterval(() => {
      setPulseIndex((prev) => (prev + 1) % HUB_SPOKES.length)
    }, 1500)
    return () => window.clearInterval(id)
  }, [hoveredIndex])

  // Clean, non-obstructive scroll-triggered stagger entrance
  useGSAP(
    () => {
      ensureGsapRegistered()
      const mm = gsap.matchMedia()

      mm.add("(prefers-reduced-motion: no-preference)", () => {
        const root = sectionRef.current
        if (!root) return

        gsap.from("[data-hub-reveal]", {
          y: 22,
          opacity: 0,
          duration: 0.55,
          stagger: 0.06,
          ease: "power3.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: root,
            start: "top 82%",
            once: true,
          },
        })

        gsap.from("[data-hub-spoke]", {
          y: 18,
          scale: 0.94,
          opacity: 0,
          duration: 0.48,
          stagger: 0.055,
          ease: "back.out(1.4)",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: "[data-hub-panel]",
            start: "top 84%",
            once: true,
          },
        })
      })

      return () => mm.revert()
    },
    { scope: sectionRef },
  )

  return (
    <section
      ref={sectionRef}
      id="plugins"
      aria-labelledby="plugins-h"
      className="full-width relative overflow-clip border-y border-inverse-border bg-inverse py-[var(--space-section)] text-inverse-foreground"
    >
      <div className="relative z-10 flex flex-wrap items-start gap-10">
        <div className="flex basis-80 grow flex-col gap-5">
          <div data-hub-reveal="" className="flex flex-col gap-3">
            <h2
              id="plugins-h"
              className="font-display text-[length:var(--text-section)] leading-tight font-semibold tracking-tight text-inverse-foreground"
            >
              {t("hubTitle")}
            </h2>
            <p className="text-sm leading-relaxed text-inverse-muted">{t("hubLead")}</p>
            <Link
              to="/plugins"
              className="inline-flex w-fit items-center gap-1.5 text-sm font-semibold text-inverse-foreground underline decoration-inverse-foreground/35 underline-offset-4 hover:decoration-inverse-foreground"
            >
              {t("hubLink")}
              <ArrowRightIcon className="size-4" />
            </Link>
          </div>

          <div className="flex flex-col divide-y divide-inverse-border border-y border-inverse-border">
            {plugins.map((plugin) => (
              <TransitionLink
                key={plugin.id}
                data-hub-reveal=""
                to="/plugins/$pluginId"
                params={{ pluginId: plugin.id }}
                transitionType="nav-forward"
                className="group flex items-center justify-between gap-4 rounded-lg px-2 -mx-2 py-3.5 active:scale-[0.99] motion-safe:transition-[transform,background-color] motion-safe:duration-150 motion-safe:ease-[var(--ease-out)] hover:bg-inverse-foreground/[0.04]"
              >
                <span className="flex min-w-0 items-center gap-3">
                  <span
                    className="flex size-10 shrink-0 items-center justify-center rounded-lg border border-inverse-border bg-inverse-card motion-safe:transition-transform motion-safe:duration-200 group-hover:-translate-y-0.5"
                    aria-hidden="true"
                  >
                    <img src={runtimeIconSrc(plugin.runtime)} alt="" width={22} height={22} className="size-5.5" />
                  </span>
                  <span className="flex min-w-0 flex-col">
                    <ViewTransition name={`plugin-title-${plugin.id}`} share="text-morph" default="none">
                      <span className="truncate text-sm font-semibold text-inverse-foreground group-hover:underline">
                        {plugin.name}
                      </span>
                    </ViewTransition>
                    <span className="truncate font-mono text-xs text-inverse-muted">
                      {plugin.id} · {plugin.runtime} · v{plugin.latestVersion}
                    </span>
                  </span>
                </span>
                <span className="flex shrink-0 items-center gap-2 font-mono text-xs text-inverse-muted tabular-nums">
                  <span>{plugin.downloadCount.toLocaleString()}</span>
                  <ArrowRightIcon className="size-3.5 motion-safe:transition-transform motion-safe:duration-150 group-hover:translate-x-0.5" />
                </span>
              </TransitionLink>
            ))}
          </div>
        </div>

        <div
          data-hub-panel=""
          data-hub-reveal=""
          className="flex basis-0 grow-[999] [min-inline-size:min(100%,46%)] flex-col gap-6 rounded-2xl border border-inverse-border bg-inverse-card p-[clamp(1.25rem,1rem+1.5vw,2.25rem)]"
        >
          <div className="flex flex-wrap items-center justify-between gap-3 border-be border-inverse-border pbe-4">
            <div className="flex items-center gap-3">
              <span className="relative flex size-11 items-center justify-center rounded-xl bg-inverse-foreground p-2">
                <img src="/icons/rust.svg" alt="" width={24} height={24} className="size-6 brightness-0 invert" />
                <span
                  aria-hidden="true"
                  className="absolute -inset-be-0.5 -inset-e-0.5 size-2.5 rounded-full border-2 border-inverse-card bg-status-ok motion-safe:animate-pulse"
                />
              </span>
              <div className="flex flex-col">
                <span className="font-mono text-sm font-semibold text-inverse-foreground">adm-daemon</span>
                <span className="font-mono text-xs text-inverse-muted">Draft 2020-12 · R2 + D1</span>
              </div>
            </div>
            <span className="inline-flex items-center gap-2 rounded-full border border-inverse-border bg-inverse px-3 py-1 font-mono text-[11px] font-medium text-inverse-foreground tabular-nums">
              <span className="size-1.5 rounded-full bg-status-ok motion-safe:animate-pulse" aria-hidden="true" />
              <span>{activeSpoke.label}</span>
              <span className="text-inverse-muted">· {activeSpoke.channel}</span>
            </span>
          </div>

          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,7.5rem),1fr))] gap-3">
            {HUB_SPOKES.map((spoke, idx) => {
              const isActive = idx === activeIndex
              return (
                <div
                  key={spoke.label}
                  data-hub-spoke=""
                  onMouseEnter={() => setHoveredIndex(idx)}
                  onMouseLeave={() => setHoveredIndex(null)}
                  className={`relative flex cursor-default flex-col items-center justify-center gap-2.5 overflow-clip rounded-xl border bg-inverse p-4 text-center motion-safe:transition-[transform,border-color,box-shadow] motion-safe:duration-200 ${
                    isActive
                      ? "-translate-y-1 border-inverse-foreground/45 shadow-md"
                      : "border-inverse-border hover:-translate-y-0.5 hover:border-inverse-foreground/30"
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className={`absolute inset-bs-2.5 inset-e-2.5 size-1.5 rounded-full transition-all duration-300 ${
                      isActive ? "scale-125 bg-status-ok" : "scale-100 bg-inverse-foreground/15"
                    }`}
                  />
                  <img
                    src={spoke.icon}
                    alt=""
                    width={28}
                    height={28}
                    className={`size-7 motion-safe:transition-transform motion-safe:duration-200 ${
                      isActive ? "scale-110" : "scale-100"
                    }`}
                  />
                  <span className="font-mono text-xs font-medium text-inverse-foreground">{spoke.label}</span>
                  <span
                    aria-hidden="true"
                    className={`pointer-events-none absolute inset-x-0 inset-be-0 h-[2px] origin-left bg-inverse-foreground/70 motion-safe:transition-transform motion-safe:duration-300 ${
                      isActive ? "scale-x-100" : "scale-x-0"
                    }`}
                  />
                </div>
              )
            })}
          </div>
        </div>
      </div>
    </section>
  )
}
