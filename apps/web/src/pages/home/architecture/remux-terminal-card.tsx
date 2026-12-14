import { CheckIcon } from "@phosphor-icons/react/dist/icons/Check"
import { useCallback, useEffect, useRef, useState } from "react"

import { Badge } from "@/components/ui/badge"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Progress } from "@/components/ui/progress"

const FULL_CMD = "adm-daemon media master.m3u8 --backend native"
const REMUX_STEPS = [
  { path: "hls/aes128_cbc.rs", detail: "120 segs", time: "94ms" },
  { path: "ts_to_mp4/remux.rs", detail: "H.264+AAC", time: "148ms" },
] as const

export function RemuxTerminalCard({ title, body }: { title: string; body: string }) {
  const [typedLen, setTypedLen] = useState(FULL_CMD.length)
  const [progress, setProgress] = useState(100)
  const [visibleSteps, setVisibleSteps] = useState(2)
  const [showDone, setShowDone] = useState(true)
  const timersRef = useRef<number[]>([])
  const rafRef = useRef<number | null>(null)

  const stopRun = useCallback(() => {
    timersRef.current.forEach((id) => window.clearTimeout(id))
    timersRef.current = []
    if (rafRef.current !== null) {
      window.cancelAnimationFrame(rafRef.current)
      rafRef.current = null
    }
  }, [])

  const replayTerminal = useCallback(() => {
    if (typeof window === "undefined") return
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return
    stopRun()

    setTypedLen(0)
    setProgress(0)
    setVisibleSteps(0)
    setShowDone(false)

    // 1. Type command smoothly over ~520ms
    const startTs = performance.now()
    const typeDuration = 520
    const tickType = (now: number) => {
      const k = Math.min(1, (now - startTs) / typeDuration)
      setTypedLen(Math.max(1, Math.round(k * FULL_CMD.length)))
      if (k < 1) {
        rafRef.current = window.requestAnimationFrame(tickType)
      }
    }
    rafRef.current = window.requestAnimationFrame(tickType)

    // 2. Ramp segment meter 0 -> 100%, reveal Rust steps & completion
    timersRef.current.push(
      window.setTimeout(() => setProgress(35), 560),
      window.setTimeout(() => {
        setProgress(68)
        setVisibleSteps(1)
      }, 900),
      window.setTimeout(() => {
        setProgress(100)
        setVisibleSteps(2)
      }, 1300),
      window.setTimeout(() => setShowDone(true), 1600),
    )
  }, [stopRun])

  useEffect(() => () => stopRun(), [stopRun])

  const segCount = Math.round((progress / 100) * 120)

  return (
    <Card
      onMouseEnter={replayTerminal}
      data-arch-remux=""
      className="flex flex-col justify-between border border-border bg-card motion-safe:transition-[transform,border-color] motion-safe:duration-200 hover:-translate-y-0.5 hover:border-primary/45"
    >
      <CardHeader className="gap-1.5">
        <CardTitle className="text-lg">{title}</CardTitle>
        <CardDescription className="leading-relaxed">{body}</CardDescription>
      </CardHeader>
      <CardContent>
        <div className="overflow-clip rounded-xl border border-terminal-border bg-terminal font-mono text-xs">
          <div className="flex items-center gap-2 border-be border-terminal-border bg-background/60 px-3.5 py-2.5">
            <span className="inline-flex gap-1.5" aria-hidden="true">
              <i className="block size-2 rounded-full bg-foreground/20" />
              <i className="block size-2 rounded-full bg-foreground/20" />
              <i className="block size-2 rounded-full bg-foreground/20" />
            </span>
            <span className="font-semibold text-foreground">adm-daemon</span>
            <span className="text-terminal-muted">native</span>
            <Badge variant="secondary" className="ms-auto font-mono text-[11px]">
              0 FFmpeg
            </Badge>
          </div>
          <div className="flex flex-col gap-3 p-4">
            <div className="flex flex-wrap items-center gap-1.5 text-terminal-foreground">
              <span className="text-primary">~/adm $</span>
              <span className="break-all">
                {FULL_CMD.slice(0, typedLen)}
                {typedLen < FULL_CMD.length ? (
                  <span className="ms-0.5 inline-block h-3.5 w-1.5 bg-primary align-middle" aria-hidden="true" />
                ) : null}
              </span>
            </div>

            <div className="flex items-center gap-3">
              <Progress value={progress} className="flex-1" />
              <span className="shrink-0 text-[11px] text-terminal-muted tabular-nums">{segCount} / 120 segs</span>
            </div>

            <div className="flex flex-col gap-1.5">
              {REMUX_STEPS.map((item, idx) => {
                const shown = idx < visibleSteps
                return (
                  <div
                    key={item.path}
                    className={`flex items-center gap-2 text-terminal-muted transition-all duration-300 ${
                      shown ? "translate-y-0 opacity-100" : "translate-y-1 opacity-20"
                    }`}
                  >
                    <CheckIcon
                      className={`size-3.5 shrink-0 ${shown ? "text-status-ok" : "text-terminal-muted/40"}`}
                      weight="bold"
                    />
                    <span className="truncate text-terminal-foreground">{item.path}</span>
                    <span className="hidden text-[11px] sm:inline">{item.detail}</span>
                    <span className="ms-auto shrink-0 tabular-nums">{item.time}</span>
                  </div>
                )
              })}
            </div>

            <div
              className={`flex items-center gap-2 border-bs border-terminal-border pbs-2.5 text-status-ok transition-all duration-300 ${
                showDone ? "translate-y-0 opacity-100" : "translate-y-1 opacity-20"
              }`}
            >
              <CheckIcon className="size-3.5 shrink-0" weight="bold" />
              <strong className="font-semibold">Written</strong>
              <span className="truncate text-terminal-muted">keynote.mp4 (+faststart)</span>
            </div>
          </div>
        </div>
      </CardContent>
    </Card>
  )
}
