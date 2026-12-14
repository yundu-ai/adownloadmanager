import { ShieldCheckIcon } from "@phosphor-icons/react/dist/icons/ShieldCheck"
import { useCallback, useEffect, useRef, useState } from "react"

import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"

const INITIAL_SWITCHES = [
  {
    id: "declarative",
    label: "Declarative capture",
    sub: "Pure JSON host matchers, auto-approved",
    on: true,
  },
  {
    id: "filename",
    label: "TS / Wasm filename hook",
    sub: "oxc + boa_engine or fuel-metered WIT",
    on: true,
  },
  {
    id: "network",
    label: "Outbound network",
    sub: "Requires domain allowlist and audit",
    on: false,
  },
  {
    id: "fs",
    label: "Filesystem write",
    sub: "Blocked unless manually approved",
    on: false,
  },
  {
    id: "process",
    label: "External process",
    sub: "Denied by default in desktop host",
    on: false,
  },
] as const

export function SandboxPermissionsCard({ title, body }: { title: string; body: string }) {
  const [enabledIds, setEnabledIds] = useState<ReadonlySet<string>>(
    () => new Set(INITIAL_SWITCHES.filter((s) => s.on).map((s) => s.id)),
  )
  const [scanIndex, setScanIndex] = useState<number>(-1)
  const timersRef = useRef<number[]>([])

  const clearTimers = useCallback(() => {
    timersRef.current.forEach((id) => window.clearTimeout(id))
    timersRef.current = []
  }, [])

  const runAuditSweep = useCallback(() => {
    if (typeof window === "undefined") return
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return
    clearTimers()
    INITIAL_SWITCHES.forEach((_, idx) => {
      timersRef.current.push(window.setTimeout(() => setScanIndex(idx), idx * 140))
    })
    timersRef.current.push(window.setTimeout(() => setScanIndex(-1), INITIAL_SWITCHES.length * 140 + 180))
  }, [clearTimers])

  useEffect(() => () => clearTimers(), [clearTimers])

  function togglePermission(id: string) {
    setEnabledIds((prev) => {
      const next = new Set(prev)
      if (next.has(id)) {
        next.delete(id)
      } else {
        next.add(id)
      }
      return next
    })
  }

  return (
    <Card
      onMouseEnter={runAuditSweep}
      data-arch-sandbox=""
      className="flex flex-col justify-between border border-border bg-card hover:-translate-y-0.5 hover:border-primary/45 motion-safe:transition-[transform,border-color] motion-safe:duration-200"
    >
      <CardHeader className="gap-1.5">
        <CardTitle className="text-lg">{title}</CardTitle>
        <CardDescription className="leading-relaxed">{body}</CardDescription>
      </CardHeader>
      <CardContent>
        <div className="overflow-clip rounded-xl border border-terminal-border bg-terminal">
          <div className="flex items-center gap-2 border-be border-terminal-border bg-background/60 px-3.5 py-2.5 text-xs">
            <ShieldCheckIcon className="size-4 text-primary" weight="duotone" />
            <span className="font-medium text-foreground">Sandbox permissions</span>
            <span className="ms-auto font-mono text-[11px] text-primary tabular-nums">
              {enabledIds.size} of {INITIAL_SWITCHES.length} on
            </span>
          </div>

          <ul className="flex flex-col divide-y divide-terminal-border/70 p-2">
            {INITIAL_SWITCHES.map((item, idx) => {
              const isOn = enabledIds.has(item.id)
              const scanning = scanIndex === idx
              return (
                <li
                  key={item.id}
                  className={`flex items-center justify-between gap-3 rounded-md px-2 py-2 transition-colors duration-200 ${
                    scanning ? "bg-primary/12" : ""
                  }`}
                >
                  <span className="flex min-w-0 flex-col">
                    <span className="truncate text-xs font-medium text-foreground">{item.label}</span>
                    <span className="truncate text-[11px] text-terminal-muted">{item.sub}</span>
                  </span>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={isOn}
                    aria-label={item.label}
                    onClick={() => togglePermission(item.id)}
                    className={`relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-transparent p-0.5 active:scale-[0.95] motion-safe:transition-[background-color,transform] motion-safe:duration-150 motion-safe:ease-[var(--ease-out)] ${
                      isOn ? "bg-primary" : "bg-secondary"
                    }`}
                  >
                    <span
                      className={`block size-4 rounded-full shadow-xs motion-safe:transition-transform motion-safe:duration-150 motion-safe:ease-[var(--ease-out)] ${
                        isOn ? "translate-x-4 bg-primary-foreground" : "translate-x-0 bg-foreground/75"
                      }`}
                    />
                  </button>
                </li>
              )
            })}
          </ul>
        </div>
      </CardContent>
    </Card>
  )
}
