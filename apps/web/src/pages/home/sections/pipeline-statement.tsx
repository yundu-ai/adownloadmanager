import { CheckCircleIcon } from "@phosphor-icons/react/dist/icons/CheckCircle"
import { FilmStripIcon } from "@phosphor-icons/react/dist/icons/FilmStrip"
import { GlobeIcon } from "@phosphor-icons/react/dist/icons/Globe"
import { HardDrivesIcon } from "@phosphor-icons/react/dist/icons/HardDrives"
import { PauseIcon } from "@phosphor-icons/react/dist/icons/Pause"
import { PlayIcon } from "@phosphor-icons/react/dist/icons/Play"
import { ShieldCheckIcon } from "@phosphor-icons/react/dist/icons/ShieldCheck"
import { StackIcon } from "@phosphor-icons/react/dist/icons/Stack"
import { useCallback, useLayoutEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"
import { Card, CardContent } from "@/components/ui/card"
import { ensureGsapRegistered, gsap, useGSAP } from "@/lib/gsap"

const PIPELINE_LANES = [
  { id: "steal", label: "8× Work-Stealing", meta: "4 KiB aligned", Icon: StackIcon },
  { id: "remux", label: "HLS / DASH Remux", meta: "0 FFmpeg", Icon: FilmStripIcon },
  { id: "verify", label: "SHA-256 Verify", meta: "Streaming", Icon: ShieldCheckIcon },
] as const

interface MeasuredPaths {
  width: number
  height: number
  entry: string
  lanes: Array<{ id: string; inPath: string; outPath: string }>
}

function cubicPath(x1: number, y1: number, x2: number, y2: number): string {
  const dx = (x2 - x1) * 0.52
  return `M ${x1.toFixed(1)} ${y1.toFixed(1)} C ${(x1 + dx).toFixed(1)} ${y1.toFixed(1)}, ${(x2 - dx).toFixed(1)} ${y2.toFixed(1)}, ${x2.toFixed(1)} ${y2.toFixed(1)}`
}

export function PipelineStatementSection() {
  const { t } = useTranslation("home")
  const sectionRef = useRef<HTMLElement>(null)
  const stageRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLDivElement>(null)
  const coreRef = useRef<HTMLDivElement>(null)
  const outputRef = useRef<HTMLDivElement>(null)
  const laneRefs = useRef<Record<string, HTMLDivElement | null>>({})
  const timelineRef = useRef<gsap.core.Timeline | null>(null)

  const [paths, setPaths] = useState<MeasuredPaths | null>(null)
  const [paused, setPaused] = useState(false)
  const [hoveredLane, setHoveredLane] = useState<string | null>(null)

  const measureConnectors = useCallback(() => {
    const stage = stageRef.current
    const input = inputRef.current
    const core = coreRef.current
    const output = outputRef.current
    if (!stage || !input || !core || !output) return

    const sr = stage.getBoundingClientRect()
    if (sr.width < 100 || sr.height < 40) return

    function rel(el: HTMLElement) {
      const r = el.getBoundingClientRect()
      return {
        left: r.left - sr.left,
        right: r.right - sr.left,
        midY: r.top - sr.top + r.height / 2,
      }
    }

    const inp = rel(input)
    const cor = rel(core)
    const out = rel(output)

    const measuredLanes: Array<{ id: string; inPath: string; outPath: string }> = []
    for (const lane of PIPELINE_LANES) {
      const el = laneRefs.current[lane.id]
      if (!el) return
      const box = rel(el)
      measuredLanes.push({
        id: lane.id,
        inPath: cubicPath(cor.right, cor.midY, box.left, box.midY),
        outPath: cubicPath(box.right, box.midY, out.left, out.midY),
      })
    }

    setPaths({
      width: sr.width,
      height: sr.height,
      entry: `M ${inp.right.toFixed(1)} ${inp.midY.toFixed(1)} L ${cor.left.toFixed(1)} ${cor.midY.toFixed(1)}`,
      lanes: measuredLanes,
    })
  }, [])

  useLayoutEffect(() => {
    measureConnectors()
    const stage = stageRef.current
    if (!stage || typeof ResizeObserver === "undefined") return
    const ro = new ResizeObserver(() => measureConnectors())
    ro.observe(stage)
    document.fonts?.ready.then(() => measureConnectors())
    return () => ro.disconnect()
  }, [measureConnectors])

  useGSAP(
    () => {
      if (!paths) return
      ensureGsapRegistered()
      const mm = gsap.matchMedia()

      mm.add("(prefers-reduced-motion: no-preference)", () => {
        const root = sectionRef.current
        if (!root) return

        function prep(selector: string) {
          const els = (root as HTMLElement).querySelectorAll<SVGPathElement>(selector)
          els.forEach((p) => {
            const len = p.getTotalLength()
            const dash = Math.max(24, Math.round(len * 0.44))
            p.style.strokeDasharray = `${dash} ${len + dash}`
            gsap.set(p, { strokeDashoffset: len + dash, opacity: 0 })
          })
          return els
        }

        const entryPulses = prep("[data-pipe-pulse='entry']")
        const branchInPulses = prep("[data-pipe-pulse='branch-in']")
        const branchOutPulses = prep("[data-pipe-pulse='branch-out']")

        const tl = gsap.timeline({ repeat: -1, repeatDelay: 0.35 })

        // Stage 1: URL -> adm-core (use standard rgba so GSAP never mis-interpolates oklch)
        tl.to(
          "[data-pipe-node='input']",
          { borderColor: "rgba(210, 240, 120, 0.72)", duration: 0.24, yoyo: true, repeat: 1 },
          0,
        )
        entryPulses.forEach((p) => {
          const len = p.getTotalLength()
          const dash = Math.max(24, Math.round(len * 0.44))
          tl.fromTo(
            p,
            { strokeDashoffset: len + dash, opacity: 1 },
            { strokeDashoffset: -dash, opacity: 1, duration: 0.52, ease: "power1.inOut" },
            0.05,
          ).set(p, { opacity: 0 }, 0.59)
        })

        // Stage 2: adm-core pulse & fan-out into 3 parallel lanes
        tl.to(
          "[data-pipe-node='core']",
          {
            boxShadow: "0 0 26px rgba(210, 240, 120, 0.3)",
            borderColor: "rgba(210, 240, 120, 0.85)",
            duration: 0.3,
            yoyo: true,
            repeat: 1,
          },
          0.5,
        )
        branchInPulses.forEach((p, idx) => {
          const len = p.getTotalLength()
          const dash = Math.max(24, Math.round(len * 0.44))
          const at = 0.6 + idx * 0.08
          tl.fromTo(
            p,
            { strokeDashoffset: len + dash, opacity: 1 },
            { strokeDashoffset: -dash, opacity: 1, duration: 0.6, ease: "power1.inOut" },
            at,
          ).set(p, { opacity: 0 }, at + 0.62)
        })

        // Stage 3: 3 parallel lanes light up
        tl.to(
          "[data-pipe-lane]",
          {
            borderColor: "rgba(210, 240, 120, 0.72)",
            backgroundColor: "rgba(29, 60, 40, 0.9)",
            duration: 0.26,
            stagger: 0.08,
            yoyo: true,
            repeat: 1,
          },
          1.06,
        )

        // Stage 4: Fan-in pulses converge to Verified MP4
        branchOutPulses.forEach((p, idx) => {
          const len = p.getTotalLength()
          const dash = Math.max(24, Math.round(len * 0.44))
          const at = 1.4 + idx * 0.08
          tl.fromTo(
            p,
            { strokeDashoffset: len + dash, opacity: 1 },
            { strokeDashoffset: -dash, opacity: 1, duration: 0.6, ease: "power1.inOut" },
            at,
          ).set(p, { opacity: 0 }, at + 0.62)
        })

        // Stage 5: Verified MP4 flash
        tl.to(
          "[data-pipe-node='output']",
          {
            boxShadow: "0 0 26px rgba(70, 200, 136, 0.34)",
            borderColor: "rgba(70, 200, 136, 0.9)",
            duration: 0.32,
            yoyo: true,
            repeat: 1,
          },
          1.98,
        )

        if (paused) {
          tl.pause()
        }
        timelineRef.current = tl
        return () => {
          timelineRef.current = null
        }
      })

      return () => mm.revert()
    },
    { scope: sectionRef, dependencies: [paths] },
  )

  function togglePause() {
    const tl = timelineRef.current
    if (!tl) return
    const next = !paused
    tl.paused(next)
    setPaused(next)
  }

  return (
    <section
      ref={sectionRef}
      id="statement"
      aria-labelledby="statement-h"
      className="flex flex-col gap-8 border-bs border-border py-[var(--space-section)]"
    >
      <div className="mx-auto flex max-w-2xl flex-col items-center gap-3 text-center">
        <h2
          id="statement-h"
          className="font-display text-[length:var(--text-section)] leading-tight font-semibold tracking-tight"
        >
          {t("statementTitle")}
        </h2>
        <p className="text-sm leading-relaxed text-muted-foreground">{t("statementLead")}</p>
      </div>

      <Card className="group/pipe relative overflow-clip border border-border bg-card/60">
        <button
          type="button"
          onClick={togglePause}
          aria-label={paused ? "Play pipeline animation" : "Pause pipeline animation"}
          data-pipe-toggle=""
          className="absolute inset-e-3 inset-be-3 z-20 hidden h-7 items-center gap-1.5 rounded-md border border-border bg-background/85 px-2.5 font-mono text-[11px] text-muted-foreground opacity-0 transition-opacity duration-150 group-hover/pipe:opacity-100 hover:border-primary/50 hover:text-foreground focus-visible:opacity-100 lg:inline-flex"
        >
          {paused ? <PlayIcon className="size-3" weight="fill" /> : <PauseIcon className="size-3" weight="fill" />}
          <span>{paused ? "Play" : "Pause"}</span>
        </button>

        <CardContent className="py-7">
          {/* Desktop exact-anchor SVG connected layout */}
          <div
            ref={stageRef}
            className="relative hidden grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,1.45fr)_minmax(0,1fr)] items-center gap-12 lg:grid"
          >
            {paths ? (
              <svg
                width={paths.width}
                height={paths.height}
                viewBox={`0 0 ${paths.width} ${paths.height}`}
                fill="none"
                aria-hidden="true"
                className="pointer-events-none absolute inset-0 size-full overflow-visible"
              >
                <defs>
                  <filter id="adm-pipe-glow" x="-25%" y="-25%" width="150%" height="150%">
                    <feGaussianBlur stdDeviation="2.8" result="blur" />
                    <feMerge>
                      <feMergeNode in="blur" />
                      <feMergeNode in="SourceGraphic" />
                    </feMerge>
                  </filter>
                </defs>

                {/* Static guide rails anchored precisely to node left/right center */}
                <path d={paths.entry} stroke="currentColor" strokeWidth="1.5" className="text-foreground/15" />
                {paths.lanes.map((lane) => {
                  const active = hoveredLane === lane.id
                  return (
                    <g key={lane.id}>
                      <path
                        d={lane.inPath}
                        stroke="currentColor"
                        strokeWidth={active ? "2" : "1.5"}
                        className={
                          active ? "text-primary/70 transition-colors" : "text-foreground/15 transition-colors"
                        }
                      />
                      <path
                        d={lane.outPath}
                        stroke="currentColor"
                        strokeWidth={active ? "2" : "1.5"}
                        className={
                          active ? "text-primary/70 transition-colors" : "text-foreground/15 transition-colors"
                        }
                      />
                    </g>
                  )
                })}

                {/* Animated luminous pulses */}
                <path
                  data-pipe-pulse="entry"
                  d={paths.entry}
                  stroke="var(--primary)"
                  strokeWidth="2.5"
                  strokeLinecap="round"
                  filter="url(#adm-pipe-glow)"
                />
                {paths.lanes.map((lane) => (
                  <g key={`pulse-${lane.id}`}>
                    <path
                      data-pipe-pulse="branch-in"
                      d={lane.inPath}
                      stroke="var(--primary)"
                      strokeWidth="2.5"
                      strokeLinecap="round"
                      filter="url(#adm-pipe-glow)"
                    />
                    <path
                      data-pipe-pulse="branch-out"
                      d={lane.outPath}
                      stroke="var(--status-ok)"
                      strokeWidth="2.5"
                      strokeLinecap="round"
                      filter="url(#adm-pipe-glow)"
                    />
                  </g>
                ))}
              </svg>
            ) : null}

            {/* Col 1: Input */}
            <div
              ref={inputRef}
              data-pipe-node="input"
              className="relative z-10 flex items-center gap-3 rounded-xl border border-border bg-background/85 p-3.5 shadow-sm"
            >
              <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-secondary text-primary">
                <GlobeIcon className="size-4.5" weight="duotone" />
              </span>
              <div className="flex min-w-0 flex-col">
                <span className="truncate text-xs font-semibold text-foreground">URL / M3U8</span>
                <span className="truncate font-mono text-[11px] text-muted-foreground">Range: bytes=0-0</span>
              </div>
            </div>

            {/* Col 2: Core */}
            <div
              ref={coreRef}
              data-pipe-node="core"
              className="relative z-10 flex items-center gap-3 rounded-xl border border-primary/45 bg-primary/12 p-3.5 shadow-sm"
            >
              <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-background p-1.5">
                <img src="/icons/rust.svg" alt="" width={22} height={22} className="size-5.5 brightness-0 invert" />
              </span>
              <div className="flex min-w-0 flex-col">
                <span className="truncate font-mono text-xs font-semibold text-foreground">adm-core</span>
                <span className="truncate font-mono text-[11px] text-primary">async scheduler</span>
              </div>
            </div>

            {/* Col 3: 3 Parallel Lanes */}
            <div className="relative z-10 flex flex-col gap-3">
              {PIPELINE_LANES.map(({ id, label, meta, Icon }) => (
                <div
                  key={id}
                  ref={(el) => {
                    laneRefs.current[id] = el
                  }}
                  data-pipe-lane={id}
                  onMouseEnter={() => setHoveredLane(id)}
                  onMouseLeave={() => setHoveredLane(null)}
                  className="flex cursor-default items-center justify-between gap-2 rounded-lg border border-border bg-background/85 px-3 py-2.5 transition-colors hover:border-primary/60"
                >
                  <span className="flex min-w-0 items-center gap-2 text-xs font-medium text-foreground">
                    <Icon className="size-4 shrink-0 text-primary" weight="duotone" />
                    <span className="truncate">{label}</span>
                  </span>
                  <Badge variant="secondary" className="shrink-0 font-mono text-[10px]">
                    {meta}
                  </Badge>
                </div>
              ))}
            </div>

            {/* Col 4: Output */}
            <div
              ref={outputRef}
              data-pipe-node="output"
              className="relative z-10 flex items-center gap-3 rounded-xl border border-status-ok/45 bg-status-ok/12 p-3.5 shadow-sm"
            >
              <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-status-ok/20 text-status-ok">
                <HardDrivesIcon className="size-4.5" weight="duotone" />
              </span>
              <div className="flex min-w-0 flex-1 flex-col">
                <span className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
                  Verified MP4
                  <CheckCircleIcon className="size-3.5 shrink-0 text-status-ok" weight="fill" />
                </span>
                <span className="truncate font-mono text-[11px] text-muted-foreground">atomic .adm.json</span>
              </div>
            </div>
          </div>

          {/* Mobile / tablet stacked fallback */}
          <div className="grid grid-cols-1 gap-3 lg:hidden">
            <div className="flex items-center gap-3 rounded-xl border border-border bg-background/70 p-4">
              <span className="flex size-10 shrink-0 items-center justify-center rounded-lg bg-secondary text-primary">
                <GlobeIcon className="size-5" weight="duotone" />
              </span>
              <div className="flex flex-col">
                <span className="text-sm font-semibold text-foreground">URL / M3U8</span>
                <span className="font-mono text-xs text-muted-foreground">Range: bytes=0-0</span>
              </div>
            </div>

            <div className="flex items-center gap-3 rounded-xl border border-primary/40 bg-primary/10 p-4">
              <span className="flex size-10 shrink-0 items-center justify-center rounded-lg bg-background p-2">
                <img src="/icons/rust.svg" alt="" width={24} height={24} className="size-6 brightness-0 invert" />
              </span>
              <div className="flex flex-col">
                <span className="font-mono text-sm font-semibold text-foreground">adm-core</span>
                <span className="font-mono text-xs text-primary">Rust · async scheduler</span>
              </div>
            </div>

            <div className="flex flex-col gap-2">
              {PIPELINE_LANES.map(({ id, label, meta, Icon }) => (
                <div
                  key={id}
                  className="flex items-center justify-between gap-2 rounded-lg border border-border bg-background/70 px-3 py-2.5"
                >
                  <span className="flex items-center gap-2 text-xs font-medium text-foreground">
                    <Icon className="size-4 shrink-0 text-primary" weight="duotone" />
                    {label}
                  </span>
                  <Badge variant="secondary" className="font-mono text-[11px]">
                    {meta}
                  </Badge>
                </div>
              ))}
            </div>

            <div className="flex items-center gap-3 rounded-xl border border-status-ok/40 bg-status-ok/10 p-4">
              <span className="flex size-10 shrink-0 items-center justify-center rounded-lg bg-status-ok/20 text-status-ok">
                <HardDrivesIcon className="size-5" weight="duotone" />
              </span>
              <div className="flex flex-col">
                <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                  Verified MP4
                  <CheckCircleIcon className="size-4 text-status-ok" weight="fill" />
                </span>
                <span className="font-mono text-xs text-muted-foreground">atomic .adm.json</span>
              </div>
            </div>
          </div>
        </CardContent>
      </Card>
    </section>
  )
}
