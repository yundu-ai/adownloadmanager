import { ArrowRightIcon } from "@phosphor-icons/react/dist/icons/ArrowRight"
import { CheckCircleIcon } from "@phosphor-icons/react/dist/icons/CheckCircle"
import { Link } from "@tanstack/react-router"
import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { ensureGsapRegistered, gsap, useGSAP } from "@/lib/gsap"

type OsName = "macOS" | "Windows" | "Linux"

const OS_TARGETS: Record<OsName, { triple: string; artifact: string }> = {
  macOS: { triple: "aarch64-apple-darwin", artifact: "universal .dmg" },
  Windows: { triple: "x86_64-pc-windows-msvc", artifact: "setup.exe + portable" },
  Linux: { triple: "x86_64-unknown-linux-gnu", artifact: ".deb + .AppImage" },
}

const OS_ORDER: readonly OsName[] = ["macOS", "Windows", "Linux"]

const ECOSYSTEM_MARKS = [
  { name: "macOS", src: "/icons/apple.svg", invert: true, kind: "os" as const, tag: "arm64 · x64" },
  { name: "Windows", src: "/icons/windows.svg", invert: false, kind: "os" as const, tag: "x64 native" },
  { name: "Linux", src: "/icons/linux-tux.svg", invert: false, kind: "os" as const, tag: "AppImage · deb" },
  { name: "Rust", src: "/icons/rust.svg", invert: true, kind: "core" as const, tag: "adm-core" },
  { name: "Chrome", src: "/icons/chrome.svg", invert: false, kind: "browser" as const, tag: "MV3 Host" },
  { name: "Edge", src: "/icons/microsoft-edge.svg", invert: false, kind: "browser" as const, tag: "MV3 Host" },
  { name: "Brave", src: "/icons/brave.svg", invert: false, kind: "browser" as const, tag: "MV3 Host" },
  { name: "Firefox", src: "/icons/firefox.svg", invert: false, kind: "browser" as const, tag: "WebExt" },
] as const

interface PlatformItemCopy {
  name: string
  desc: string
  archValue?: string
  pkgValue: string
}

function isOsName(name: string): name is OsName {
  return name === "macOS" || name === "Windows" || name === "Linux"
}

export function PlatformsSection() {
  const { t } = useTranslation("home")
  const sectionRef = useRef<HTMLElement>(null)
  const rawPlatforms = t("platforms", { returnObjects: true })
  const platforms = Array.isArray(rawPlatforms) ? (rawPlatforms as PlatformItemCopy[]) : []

  const [cycleIndex, setCycleIndex] = useState(0)
  const [hoveredOs, setHoveredOs] = useState<OsName | null>(null)
  const [hoveredMark, setHoveredMark] = useState<string | null>(null)

  const activeOs: OsName = hoveredOs ?? OS_ORDER[cycleIndex] ?? "macOS"
  const activeTarget = OS_TARGETS[activeOs]

  // Auto-cycle across macOS -> Windows -> Linux when user isn't hovering
  useEffect(() => {
    if (typeof window === "undefined") return
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return
    if (hoveredOs !== null || hoveredMark !== null) return
    const id = window.setInterval(() => {
      setCycleIndex((prev) => (prev + 1) % OS_ORDER.length)
    }, 2200)
    return () => window.clearInterval(id)
  }, [hoveredOs, hoveredMark])

  // Scroll-triggered staggered reveal for left platform rows + right ecosystem tiles
  useGSAP(
    () => {
      ensureGsapRegistered()
      const mm = gsap.matchMedia()

      mm.add("(prefers-reduced-motion: no-preference)", () => {
        const root = sectionRef.current
        if (!root) return

        gsap.from("[data-plat-reveal]", {
          y: 22,
          opacity: 0,
          duration: 0.55,
          stagger: 0.07,
          ease: "power3.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: root,
            start: "top 82%",
            once: true,
          },
        })

        gsap.from("[data-plat-tile]", {
          y: 18,
          scale: 0.93,
          opacity: 0,
          duration: 0.48,
          stagger: 0.05,
          ease: "back.out(1.4)",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: "[data-plat-matrix]",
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
    <section ref={sectionRef} id="platforms" aria-labelledby="platforms-h" className="py-[var(--space-section)]">
      <div className="flex flex-wrap items-center gap-10">
        <div className="flex grow basis-80 flex-col gap-5">
          <div data-plat-reveal="" className="flex flex-col gap-3">
            <h2
              id="platforms-h"
              className="font-display text-[length:var(--text-section)] leading-tight font-semibold tracking-tight"
            >
              {t("platformsTitle")}
            </h2>
            <p className="text-sm leading-relaxed text-muted-foreground">{t("platformsLead")}</p>
          </div>

          <ul className="flex flex-col divide-y divide-border border-y border-border">
            {platforms.map((item) => {
              const os = isOsName(item.name) ? item.name : null
              const isActive = os === activeOs
              return (
                <li
                  key={item.name}
                  data-plat-reveal=""
                  onMouseEnter={() => {
                    if (os) setHoveredOs(os)
                  }}
                  onMouseLeave={() => setHoveredOs(null)}
                  className={`relative -mx-3 flex cursor-default items-center justify-between gap-4 rounded-lg px-3 py-3.5 motion-safe:transition-[background-color,transform] motion-safe:duration-200 ${
                    isActive ? "bg-primary/[0.07]" : "hover:bg-foreground/[0.03]"
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className={`pointer-events-none absolute inset-y-2 inset-s-0 w-[2.5px] origin-center rounded-full bg-primary motion-safe:transition-transform motion-safe:duration-200 ${
                      isActive ? "scale-y-100" : "scale-y-0"
                    }`}
                  />
                  <div className="flex min-w-0 flex-col gap-0.5">
                    <span className="flex items-center gap-2 text-sm font-semibold text-foreground">
                      <span>{item.name}</span>
                      {item.archValue ? (
                        <span
                          className={`rounded px-1.5 py-0.5 font-mono text-[10px] font-normal motion-safe:transition-colors ${
                            isActive ? "bg-primary/18 text-primary" : "bg-secondary text-muted-foreground"
                          }`}
                        >
                          {item.archValue}
                        </span>
                      ) : null}
                    </span>
                    <span className="text-xs text-muted-foreground">{item.desc}</span>
                  </div>
                  <span
                    className={`shrink-0 font-mono text-xs tabular-nums motion-safe:transition-transform motion-safe:duration-200 ${
                      isActive ? "translate-x-0.5 font-medium text-primary" : "text-primary/80"
                    }`}
                  >
                    {item.pkgValue}
                  </span>
                </li>
              )
            })}
          </ul>

          <div data-plat-reveal="">
            <Button variant="link" className="h-auto w-fit px-0" render={<Link to="/download" />} nativeButton={false}>
              {t("platformsLink")}
              <ArrowRightIcon data-icon="inline-end" />
            </Button>
          </div>
        </div>

        <div
          data-plat-matrix=""
          data-plat-reveal=""
          role="img"
          aria-label="Supported desktop platforms macOS, Windows, Linux and browsers Chrome, Edge, Brave, Firefox built in Rust"
          className="flex grow-[999] basis-0 flex-col gap-4 rounded-2xl border border-border bg-card/60 p-[clamp(1rem,0.75rem+1.2vw,1.75rem)] [min-inline-size:min(100%,46%)]"
        >
          {/* Live target triple bar synced with active OS */}
          <div className="flex flex-wrap items-center justify-between gap-2 border-be border-border pbe-3 font-mono text-xs">
            <span className="flex min-w-0 items-center gap-2 text-foreground">
              <span className="size-2 shrink-0 rounded-full bg-primary motion-safe:animate-pulse" aria-hidden="true" />
              <span className="truncate font-semibold">{activeTarget.triple}</span>
            </span>
            <Badge variant="secondary" className="gap-1 font-mono text-[11px]">
              <CheckCircleIcon className="size-3 text-status-ok" weight="fill" />
              <span>{activeTarget.artifact}</span>
            </Badge>
          </div>

          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,7.5rem),1fr))] gap-3">
            {ECOSYSTEM_MARKS.map((mark) => {
              const isSelectedOs = mark.kind === "os" && mark.name === activeOs
              const isOtherOs = mark.kind === "os" && mark.name !== activeOs
              const isDirectHover = hoveredMark === mark.name
              const isPaired = mark.kind === "core" || mark.kind === "browser"
              const highlighted = isSelectedOs || isDirectHover

              return (
                <div
                  key={mark.name}
                  data-plat-tile=""
                  onMouseEnter={() => {
                    setHoveredMark(mark.name)
                    if (isOsName(mark.name)) {
                      setHoveredOs(mark.name)
                    }
                  }}
                  onMouseLeave={() => {
                    setHoveredMark(null)
                    setHoveredOs(null)
                  }}
                  className={`relative flex cursor-default flex-col items-center justify-center gap-2.5 overflow-clip rounded-xl border p-4 text-center motion-safe:transition-[transform,border-color,background-color,opacity] motion-safe:duration-200 ${
                    highlighted
                      ? "-translate-y-1 border-primary/55 bg-primary/10"
                      : isPaired
                        ? "border-border bg-background/75 hover:-translate-y-0.5 hover:border-primary/45"
                        : isOtherOs
                          ? "border-border/70 bg-background/45 opacity-65 hover:opacity-100"
                          : "border-border bg-background/70"
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className={`absolute inset-e-2.5 inset-bs-2.5 size-1.5 rounded-full motion-safe:transition-all motion-safe:duration-200 ${
                      highlighted
                        ? "scale-125 bg-primary"
                        : mark.kind === "core"
                          ? "bg-status-ok"
                          : isPaired
                            ? "bg-status-ok/55"
                            : "bg-muted-foreground/25"
                    }`}
                  />
                  <img
                    src={mark.src}
                    alt=""
                    width={32}
                    height={32}
                    className={`${mark.invert ? "size-8 brightness-0 invert" : "size-8"} motion-safe:transition-transform motion-safe:duration-200 ${
                      highlighted ? "scale-110" : "scale-100"
                    }`}
                  />
                  <div className="flex flex-col gap-0.5">
                    <span className="font-mono text-xs font-medium text-foreground">{mark.name}</span>
                    <span className="font-mono text-[10px] text-muted-foreground">{mark.tag}</span>
                  </div>
                  <span
                    aria-hidden="true"
                    className={`pointer-events-none absolute inset-x-0 inset-be-0 h-[2px] origin-left bg-primary motion-safe:transition-transform motion-safe:duration-300 ${
                      highlighted ? "scale-x-100" : "scale-x-0"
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
