import { ArrowRightIcon } from "@phosphor-icons/react/dist/icons/ArrowRight"
import { Link } from "@tanstack/react-router"
import { startTransition, useRef } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card } from "@/components/ui/card"
import { ensureGsapRegistered, gsap, ScrollTrigger, useGSAP } from "@/lib/gsap"
import { useWorkbenchStore, workbenchActions, workbenchSelectors } from "@/stores/workbench"

import { WORKBENCH_QUEUE_TAIL, WORKBENCH_TASKS } from "./data"

const TONE_BADGE: Record<string, string> = {
  "1": "bg-primary/18 text-primary",
  "2": "bg-status-ok/18 text-status-ok",
  "3": "bg-status-warn/18 text-status-warn",
  "4": "bg-secondary text-secondary-foreground",
  "5": "bg-muted text-muted-foreground",
}

const SEGMENT_TONE_CLASS = {
  ok: "bg-status-ok",
  warn: "bg-status-warn",
  steal: "bg-status-steal",
} as const

// Normalized scroll boundaries inside the pinned stage:
// 0.00 -> 0.24: four panels fly in and lock into the whole workbench
// 0.24 -> 1.00: four chapters scrub through the 4 interactive tasks (left sidebar + right inspector)
const CHAPTER_START = 0.24
const CHAPTER_SPAN = 1 - CHAPTER_START
const CHAPTER_COUNT = WORKBENCH_TASKS.length

export function WorkbenchSection() {
  const { t } = useTranslation("home")
  const sectionRef = useRef<HTMLElement>(null)
  const inspectorBodyRef = useRef<HTMLDivElement>(null)
  const pinTriggerRef = useRef<ScrollTrigger | null>(null)
  const selectedId = useWorkbenchStore(workbenchSelectors.selectedTaskId)
  const bisected = useWorkbenchStore(workbenchSelectors.bisected)

  useGSAP(
    () => {
      ensureGsapRegistered()
      const mm = gsap.matchMedia()
      let alive = true

      mm.add("(min-width: 1024px) and (prefers-reduced-motion: no-preference)", () => {
        const root = sectionRef.current
        if (!root) return

        gsap.set("[data-pl-word]", { opacity: 1, scale: 1, y: 0, display: "flex" })
        gsap.set("[data-pl-header]", { opacity: 0, y: -20 })
        gsap.set("[data-pl-bg]", { opacity: 0 })
        gsap.set("[data-pl-frame]", {
          boxShadow: "0 0 0 0 rgba(0, 0, 0, 0)",
        })
        gsap.set("[data-pl-bar]", { y: -140, opacity: 0 })
        gsap.set("[data-pl-side]", { x: -220, opacity: 0 })
        gsap.set("[data-pl-main]", { x: 220, opacity: 0 })
        gsap.set("[data-pl-term]", { y: 150, opacity: 0 })

        let lastStepKey = ""

        const tl = gsap.timeline({
          scrollTrigger: {
            trigger: root,
            start: "top top",
            end: "+=2600",
            pin: true,
            pinSpacing: true,
            scrub: 0.4,
            anticipatePin: 1,
            onUpdate: (self) => {
              const p = self.progress
              const chapterArea = Math.max(0, Math.min(0.9999, (p - CHAPTER_START) / CHAPTER_SPAN))
              const rawIdx = p < CHAPTER_START ? 0 : Math.floor(chapterArea * CHAPTER_COUNT)
              const chapterIdx = Math.min(CHAPTER_COUNT - 1, Math.max(0, rawIdx))
              const localProgress = p < CHAPTER_START ? 0 : chapterArea * CHAPTER_COUNT - chapterIdx

              // Update left-sidebar live progress bar per task without causing React re-renders
              const bars = root.querySelectorAll<HTMLElement>("[data-chapter-bar]")
              bars.forEach((bar, idx) => {
                const fill = idx < chapterIdx ? 1 : idx === chapterIdx ? localProgress : 0
                bar.style.transform = `scaleX(${fill.toFixed(3)})`
              })

              // Inside chapter 0 (linux iso), demonstrate slow tail first then trigger 4 KiB work-stealing at 45%
              const nextTask = WORKBENCH_TASKS[chapterIdx]
              if (!nextTask) return
              const nextBisected = chapterIdx === 0 ? localProgress >= 0.42 : true
              const stepKey = `${nextTask.id}:${nextBisected ? "1" : "0"}`

              if (stepKey !== lastStepKey) {
                lastStepKey = stepKey
                startTransition(() => {
                  workbenchActions.selectTask(nextTask.id)
                  if (chapterIdx === 0) {
                    workbenchActions.setBisected(nextBisected)
                  }
                })
              }
            },
          },
        })

        pinTriggerRef.current = tl.scrollTrigger ?? null

        // Phase 1 (0.00 -> 0.19): Giant "4 KiB" recedes while the 4 panels fly in from all 4 edges
        tl.to("[data-pl-word]", { scale: 0.4, opacity: 0, y: -20, duration: 0.15, ease: "power2.inOut" }, 0)
          .to("[data-pl-bar]", { y: 0, opacity: 1, duration: 0.16, ease: "power3.out" }, 0.02)
          .to("[data-pl-side]", { x: 0, opacity: 1, duration: 0.17, ease: "power3.out" }, 0.03)
          .to("[data-pl-main]", { x: 0, opacity: 1, duration: 0.17, ease: "power3.out" }, 0.04)
          .to("[data-pl-term]", { y: 0, opacity: 1, duration: 0.17, ease: "power3.out" }, 0.05)

        // Phase 2 (0.18 -> 0.24): Frame locks together and header arrives before chapter stepping starts
        tl.to("[data-pl-bg]", { opacity: 1, duration: 0.06, ease: "power2.out" }, 0.16)
          .to(
            "[data-pl-frame]",
            {
              boxShadow: "0 0 0 1px rgba(210, 240, 120, 0.45), 0 24px 64px -20px rgba(0, 0, 0, 0.75)",
              scale: 1.012,
              duration: 0.04,
              ease: "power2.out",
            },
            0.18,
          )
          .to(
            "[data-pl-frame]",
            {
              boxShadow: "0 0 0 1px rgba(240, 246, 242, 0.12), 0 24px 64px -20px rgba(0, 0, 0, 0.75)",
              scale: 1,
              duration: 0.04,
              ease: "power2.inOut",
            },
            0.22,
          )
          .set("[data-pl-word]", { display: "none" }, 0.2)
          .to("[data-pl-header]", { opacity: 1, y: 0, duration: 0.08, ease: "power2.out" }, 0.16)

        // Hold timeline length to 1.0 so ScrollTrigger progress maps cleanly 0 -> 1 across the 2600px span
        tl.to({}, { duration: 0.74 }, 0.26)

        document.fonts?.ready.then(() => {
          if (alive) {
            ScrollTrigger.refresh()
          }
        })

        return () => {
          pinTriggerRef.current = null
        }
      })

      return () => {
        alive = false
        mm.revert()
      }
    },
    { scope: sectionRef },
  )

  // Crisp micro-transition on the right inspector whenever the active task switches (via scroll or click)
  useGSAP(
    () => {
      if (typeof window === "undefined") return
      if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return
      gsap.fromTo(
        "[data-wb-swap]",
        { y: 10, opacity: 0.45 },
        { y: 0, opacity: 1, duration: 0.28, stagger: 0.04, ease: "power2.out", overwrite: "auto" },
      )
    },
    { scope: inspectorBodyRef, dependencies: [selectedId] },
  )

  const activeIndex = Math.max(
    0,
    WORKBENCH_TASKS.findIndex((item) => item.id === selectedId),
  )
  const activeTask = WORKBENCH_TASKS[activeIndex] ?? WORKBENCH_TASKS[0]
  const activeSegments =
    activeTask.canSteal && bisected && activeTask.stolenSegments ? activeTask.stolenSegments : activeTask.segments
  const activeLogs = activeTask.canSteal && bisected && activeTask.stolenLogs ? activeTask.stolenLogs : activeTask.logs

  function handleSelectTask(taskId: string, index: number) {
    startTransition(() => workbenchActions.selectTask(taskId))
    const trigger = pinTriggerRef.current
    if (trigger && trigger.isActive) {
      const targetProgress = CHAPTER_START + ((index + 0.55) / CHAPTER_COUNT) * CHAPTER_SPAN
      const targetY = trigger.start + (trigger.end - trigger.start) * targetProgress
      window.scrollTo({ top: targetY, behavior: "smooth" })
    }
  }

  return (
    <section
      ref={sectionRef}
      id="workbench"
      aria-labelledby="workbench-h"
      className="relative flex min-h-[100svh] flex-col justify-center gap-8 border-bs border-border py-[clamp(4.5rem,5.5vh,5.5rem)]"
    >
      {/* Opening display word for the pinned desktop stage */}
      <div
        data-pl-word=""
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 z-30 hidden items-center justify-center will-change-transform"
      >
        <div className="flex flex-col items-center gap-2 text-center">
          <span className="font-display text-[clamp(4.5rem,13vw,12rem)] leading-none font-semibold tracking-[-0.05em] text-primary">
            4 KiB
          </span>
          <span className="font-mono text-sm tracking-widest text-muted-foreground uppercase">
            8× Work-Stealing Engine
          </span>
        </div>
      </div>

      <div data-pl-header="" className="flex flex-wrap items-end justify-between gap-6 will-change-transform">
        <h2
          id="workbench-h"
          className="max-w-xl font-display text-[length:var(--text-section)] leading-tight font-semibold tracking-tight"
        >
          {t("workbenchTitle")}
        </h2>
        <div className="flex max-w-lg flex-col items-start gap-3">
          <p className="text-sm leading-relaxed text-muted-foreground">{t("workbenchLead")}</p>
          <Button variant="link" className="h-auto px-0" render={<Link to="/download" />} nativeButton={false}>
            {t("workbenchLink")}
            <ArrowRightIcon data-icon="inline-end" />
          </Button>
        </div>
      </div>

      <Card
        data-pl-frame=""
        role="region"
        aria-label="ADM interactive desktop workbench"
        className="relative gap-0 overflow-clip border-0 bg-transparent py-0 shadow-2xl will-change-transform"
      >
        {/* Solid theme-aware backdrop faded via GPU opacity (avoids GSAP oklch color interpolation bug) */}
        <div
          data-pl-bg=""
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 rounded-[inherit] border border-border bg-terminal"
        />
        {/* Panel 1 (top): Desktop toolbar with live chapter step indicator */}
        <div
          data-pl-bar=""
          className="relative z-10 flex flex-wrap items-center gap-3 border-be border-terminal-border bg-card/80 px-4 py-2.5 text-xs text-muted-foreground will-change-transform"
        >
          <span className="inline-flex gap-1.5" aria-hidden="true">
            <i className="block size-2.5 rounded-full bg-foreground/20" />
            <i className="block size-2.5 rounded-full bg-foreground/20" />
            <i className="block size-2.5 rounded-full bg-foreground/20" />
          </span>
          <span className="font-mono">
            adm-desktop <span className="text-muted-foreground/50">/</span>{" "}
            <strong className="font-medium text-foreground">Active queue</strong>
          </span>
          <span
            data-chapter-indicator=""
            className="ms-auto inline-flex items-center gap-2 rounded-md border border-primary/30 bg-primary/10 px-2.5 py-1 font-mono text-[11px] font-medium text-primary tabular-nums"
          >
            <span>
              0{activeIndex + 1} / 0{CHAPTER_COUNT}
            </span>
            <span className="hidden text-terminal-muted sm:inline">· {activeTask.status}</span>
          </span>
        </div>

        <div className="relative z-10 flex flex-wrap">
          {/* Panel 2 (left): Scroll-linked chapter sidebar */}
          <div
            data-pl-side=""
            className="flex basis-80 grow flex-col border-be border-terminal-border will-change-transform lg:border-e lg:border-be-0"
          >
            <div className="flex items-center justify-between border-be border-terminal-border px-4 py-2 font-mono text-[11px] text-terminal-muted uppercase">
              <span>Task</span>
              <span>Rate</span>
            </div>

            <ul className="flex flex-col divide-y divide-terminal-border/60 p-2">
              {WORKBENCH_TASKS.map((task, idx) => {
                const isActive = task.id === activeTask.id
                return (
                  <li key={task.id}>
                    <button
                      type="button"
                      aria-current={isActive ? "step" : undefined}
                      onClick={() => handleSelectTask(task.id, idx)}
                      className={`relative flex w-full cursor-pointer items-center gap-3 overflow-clip rounded-lg px-2.5 py-2.5 text-start active:scale-[0.99] motion-safe:transition-[transform,background-color] motion-safe:duration-150 motion-safe:ease-[var(--ease-out)] ${
                        isActive ? "bg-primary/14 ring-1 ring-primary/40" : "hover:bg-foreground/5"
                      }`}
                    >
                      <span
                        className={`flex size-8 shrink-0 items-center justify-center rounded-md font-mono text-[11px] font-semibold ${TONE_BADGE[task.tone] ?? TONE_BADGE["1"]}`}
                        aria-hidden="true"
                      >
                        {task.tag}
                      </span>
                      <span className="flex min-w-0 flex-1 flex-col">
                        <span className="truncate text-xs font-medium text-foreground">{task.filename}</span>
                        <span className="truncate font-mono text-[11px] text-terminal-muted">
                          {task.host} · {task.protocol}
                        </span>
                      </span>
                      <span className="shrink-0 font-mono text-xs text-primary tabular-nums">{task.rate}</span>
                      {/* Scroll progress bar tracking current chapter duration */}
                      <span
                        data-chapter-bar=""
                        aria-hidden="true"
                        className="pointer-events-none absolute inset-x-0 inset-be-0 h-[2px] origin-left scale-x-0 bg-primary/80"
                      />
                    </button>
                  </li>
                )
              })}

              {WORKBENCH_QUEUE_TAIL.map((item) => (
                <li key={item.name} className="flex items-center gap-3 px-2.5 py-2 opacity-50" aria-hidden="true">
                  <span
                    className={`flex size-8 shrink-0 items-center justify-center rounded-md font-mono text-[11px] font-semibold ${TONE_BADGE[item.tone] ?? TONE_BADGE["5"]}`}
                  >
                    {item.tag}
                  </span>
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate text-xs text-foreground">{item.name}</span>
                    <span className="truncate font-mono text-[11px] text-terminal-muted">{item.sub}</span>
                  </span>
                  <span className="shrink-0 font-mono text-xs text-terminal-muted">{item.age}</span>
                </li>
              ))}
            </ul>
          </div>

          {/* Panel 3 & 4 (right): Live inspector that swaps smoothly on scroll or click */}
          <div
            ref={inspectorBodyRef}
            className="flex basis-0 grow-[999] [min-inline-size:min(100%,52%)] flex-col gap-5 p-[clamp(1rem,0.75rem+1.2vw,1.75rem)]"
          >
            <div data-pl-main="" className="flex flex-col gap-5 will-change-transform">
              <div data-wb-swap="" className="flex flex-wrap items-start justify-between gap-3">
                <div className="flex flex-col gap-1">
                  <div className="text-base font-semibold text-foreground">{activeTask.filename}</div>
                  <div className="font-mono text-xs text-terminal-muted">
                    {activeTask.size} · {activeTask.protocol} · {activeTask.status}
                  </div>
                </div>
                {activeTask.canSteal ? (
                  <Button
                    type="button"
                    size="sm"
                    variant={bisected ? "outline" : "default"}
                    onClick={() => startTransition(() => workbenchActions.toggleBisect())}
                    data-wb-steal=""
                  >
                    {bisected ? t("workbenchResetSegments") : t("workbenchSimulateSteal")}
                  </Button>
                ) : (
                  <Badge variant="secondary" className="font-mono">
                    {activeTask.rate}
                  </Badge>
                )}
              </div>

              <div
                data-wb-swap=""
                className="flex h-9 w-full overflow-clip rounded-lg border border-terminal-border bg-background"
                aria-hidden="true"
              >
                {activeSegments.map((seg) => {
                  const widthPct = seg.endPct - seg.startPct
                  const filledRatio =
                    widthPct > 0 ? Math.min(100, ((seg.donePct - seg.startPct) / widthPct) * 100) : 0
                  return (
                    <div
                      key={seg.id}
                      data-wb-seg=""
                      className="relative flex items-center justify-center border-e border-terminal last:border-e-0 motion-safe:transition-[inline-size] motion-safe:duration-300 motion-safe:ease-[var(--ease-out)]"
                      style={{ inlineSize: `${widthPct}%` }}
                    >
                      <div
                        className={`absolute inset-y-0 inset-s-0 ${SEGMENT_TONE_CLASS[seg.tone]} motion-safe:transition-[inline-size] motion-safe:duration-300 motion-safe:ease-[var(--ease-out)]`}
                        style={{ inlineSize: `${filledRatio}%` }}
                      />
                      <span
                        className={`relative z-10 font-mono text-[11px] font-semibold ${
                          filledRatio < 55 ? "text-foreground" : "text-primary-foreground"
                        }`}
                      >
                        {seg.shortId}
                      </span>
                    </div>
                  )
                })}
              </div>

              <div
                data-wb-swap=""
                className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,8.5rem),1fr))] gap-2.5"
              >
                {activeSegments.slice(0, 4).map((seg) => (
                  <div
                    key={seg.id}
                    className="flex flex-col gap-0.5 rounded-lg border border-terminal-border bg-card/50 px-3 py-2 font-mono text-xs"
                  >
                    <strong className="font-semibold text-foreground">{seg.id}</strong>
                    <span className="text-primary tabular-nums">{seg.speed}</span>
                    <span className="text-[11px] text-terminal-muted tabular-nums">
                      {seg.startPct}%–{seg.endPct}%
                    </span>
                  </div>
                ))}
              </div>
            </div>

            <div
              data-pl-term=""
              data-wb-swap=""
              className="flex flex-col gap-1.5 rounded-lg border border-terminal-border bg-background/80 p-3.5 font-mono text-xs leading-relaxed text-terminal-foreground will-change-transform"
              aria-label="adm-daemon live trace"
            >
              {activeLogs.map((line) => (
                <span key={line} className="flex gap-2">
                  <b className="select-none text-primary">$</b>
                  <span className="break-all">{line}</span>
                </span>
              ))}
            </div>
          </div>
        </div>
      </Card>
    </section>
  )
}
