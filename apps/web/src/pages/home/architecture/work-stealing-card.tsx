import { CheckIcon } from "@phosphor-icons/react/dist/icons/Check"
import { CircleNotchIcon } from "@phosphor-icons/react/dist/icons/CircleNotch"
import { useCallback, useEffect, useRef, useState } from "react"

import { Badge } from "@/components/ui/badge"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"

const PIPELINE_STEPS = [
  {
    id: "probe",
    icon: "/icons/rust.svg",
    invert: true,
    name: "Range probe",
    cmd: "bytes=0-0",
    time: "42ms",
    doneMs: 320,
  },
  {
    id: "alloc",
    icon: "/icons/sqlite.svg",
    invert: false,
    name: "Preallocate",
    cmd: "write_at 4 KiB",
    time: "18ms",
    doneMs: 700,
  },
  {
    id: "bisect",
    icon: "/icons/rust.svg",
    invert: true,
    name: "Bisect W3 tail",
    cmd: "65.5%..75.0%",
    time: "1.1s",
    doneMs: 1750,
  },
  {
    id: "hash",
    icon: "/icons/zip.svg",
    invert: false,
    name: "SHA-256",
    cmd: "verify digest",
    time: "0.3s",
    doneMs: 2450,
  },
] as const

export function WorkStealingCard({ title, body }: { title: string; body: string }) {
  // activeStep: 0..3 running index, 4 = all verified
  const [activeStep, setActiveStep] = useState(2)
  const timersRef = useRef<number[]>([])

  const clearTimers = useCallback(() => {
    timersRef.current.forEach((id) => window.clearTimeout(id))
    timersRef.current = []
  }, [])

  const playCycle = useCallback(
    (loopAfter: boolean) => {
      if (typeof window === "undefined") return
      if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
        setActiveStep(4)
        return
      }
      clearTimers()
      setActiveStep(0)
      const seq: Array<[number, number]> = [
        [380, 1],
        [820, 2],
        [1850, 3],
        [2500, 4],
      ]
      for (const [delay, step] of seq) {
        timersRef.current.push(window.setTimeout(() => setActiveStep(step), delay))
      }
      if (loopAfter) {
        timersRef.current.push(window.setTimeout(() => playCycle(true), 3700))
      }
    },
    [clearTimers],
  )

  useEffect(() => {
    playCycle(true)
    return () => clearTimers()
  }, [playCycle, clearTimers])

  const allDone = activeStep >= PIPELINE_STEPS.length
  const elapsedLabel =
    activeStep === 0
      ? "0.1s"
      : activeStep === 1
        ? "0.5s"
        : activeStep === 2
          ? "1.6s"
          : activeStep === 3
            ? "2.4s"
            : "2.7s"

  return (
    <Card
      onMouseEnter={() => playCycle(true)}
      data-arch-ws=""
      className="flex flex-col justify-between border border-border bg-card hover:-translate-y-0.5 hover:border-primary/45 motion-safe:transition-[transform,border-color] motion-safe:duration-200"
    >
      <CardHeader className="gap-1.5">
        <CardTitle className="text-lg">{title}</CardTitle>
        <CardDescription className="leading-relaxed">{body}</CardDescription>
      </CardHeader>
      <CardContent>
        <div className="overflow-clip rounded-xl border border-terminal-border bg-terminal">
          <div className="flex items-center gap-2 border-be border-terminal-border bg-background/60 px-3.5 py-2.5 font-mono text-xs">
            <span className="font-semibold text-foreground">adm-core</span>
            <span className="text-terminal-muted">/</span>
            <code className="text-primary">work-steal</code>
            <span className="text-terminal-muted">#8</span>
            <span className="ms-auto text-terminal-muted tabular-nums">{elapsedLabel}</span>
            <Badge variant={allDone ? "secondary" : "default"} className="font-mono text-[11px]">
              {allDone ? "Verified" : "Stealing"}
            </Badge>
          </div>
          <ol className="flex flex-col divide-y divide-terminal-border/70 p-2">
            {PIPELINE_STEPS.map((step, idx) => {
              const state = idx < activeStep ? "done" : idx === activeStep ? "running" : "queued"
              return (
                <li
                  key={step.id}
                  className={`relative flex items-center gap-2.5 overflow-clip rounded-md px-2 py-2 font-mono text-xs transition-colors duration-200 ${
                    state === "running" ? "bg-primary/10" : ""
                  }`}
                >
                  <span
                    className={
                      state === "done"
                        ? "flex size-5 shrink-0 items-center justify-center rounded-full bg-status-ok/20 text-status-ok"
                        : state === "running"
                          ? "flex size-5 shrink-0 items-center justify-center rounded-full bg-primary/20 text-primary"
                          : "flex size-5 shrink-0 items-center justify-center rounded-full bg-muted text-muted-foreground"
                    }
                  >
                    {state === "done" ? (
                      <CheckIcon className="size-3" weight="bold" />
                    ) : state === "running" ? (
                      <CircleNotchIcon className="size-3 motion-safe:animate-spin" />
                    ) : (
                      <span className="size-1.5 rounded-full bg-current" />
                    )}
                  </span>
                  <img
                    src={step.icon}
                    alt=""
                    width={16}
                    height={16}
                    className={step.invert ? "size-4 shrink-0 brightness-0 invert" : "size-4 shrink-0"}
                  />
                  <span className="truncate font-sans text-xs font-medium text-foreground">{step.name}</span>
                  <code className="hidden truncate text-[11px] text-terminal-muted sm:inline">{step.cmd}</code>
                  <span className="ms-auto shrink-0 text-[11px] text-terminal-muted tabular-nums">
                    {state === "queued" ? "Queued" : state === "running" ? "Running…" : step.time}
                  </span>
                  <span
                    aria-hidden="true"
                    className={`pointer-events-none absolute inset-x-0 inset-be-0 h-[1.5px] origin-left bg-primary/70 transition-transform duration-500 ${
                      state === "done"
                        ? "scale-x-100 bg-status-ok/60"
                        : state === "running"
                          ? "scale-x-75"
                          : "scale-x-0"
                    }`}
                  />
                </li>
              )
            })}
          </ol>
        </div>
      </CardContent>
    </Card>
  )
}
