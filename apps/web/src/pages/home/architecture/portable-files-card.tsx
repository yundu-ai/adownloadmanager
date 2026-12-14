import { CheckCircleIcon } from "@phosphor-icons/react/dist/icons/CheckCircle"
import { useCallback, useEffect, useRef, useState } from "react"

import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"

const ISOLATED_FILES = [
  { icon: "/icons/sqlite.svg", invert: false, name: "adm.db (WAL)", kind: "SQLite" },
  { icon: "/icons/json.svg", invert: false, name: "manifest.json", kind: "Draft 2020-12" },
  { icon: "/icons/rust.svg", invert: true, name: "portable.flag", kind: "adm-platform" },
  { icon: "/icons/typescript.svg", invert: false, name: "douyin/plugin.ts", kind: "oxc + boa" },
  { icon: "/icons/zip.svg", invert: false, name: "plugin-bundle.zip", kind: "SHA-256" },
  { icon: "/icons/javascript.svg", invert: false, name: "ipc_token", kind: "Bearer auth" },
] as const

export function PortableFilesCard({ title, body }: { title: string; body: string }) {
  // verifiedCount: 0..6 (6 = all isolated)
  const [verifiedCount, setVerifiedCount] = useState<number>(ISOLATED_FILES.length)
  const timersRef = useRef<number[]>([])

  const clearTimers = useCallback(() => {
    timersRef.current.forEach((id) => window.clearTimeout(id))
    timersRef.current = []
  }, [])

  const replayIsolationWave = useCallback(() => {
    if (typeof window === "undefined") return
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return
    clearTimers()
    setVerifiedCount(0)
    ISOLATED_FILES.forEach((_, idx) => {
      timersRef.current.push(window.setTimeout(() => setVerifiedCount(idx + 1), 160 + idx * 180))
    })
  }, [clearTimers])

  useEffect(() => () => clearTimers(), [clearTimers])

  const isScanning = verifiedCount < ISOLATED_FILES.length

  return (
    <Card
      onMouseEnter={replayIsolationWave}
      data-arch-files=""
      className="flex flex-col justify-between border border-border bg-card motion-safe:transition-[transform,border-color] motion-safe:duration-200 hover:-translate-y-0.5 hover:border-primary/45"
    >
      <CardHeader className="gap-1.5">
        <CardTitle className="text-lg">{title}</CardTitle>
        <CardDescription className="leading-relaxed">{body}</CardDescription>
      </CardHeader>
      <CardContent>
        <div className="overflow-clip rounded-xl border border-terminal-border bg-terminal">
          <div className="flex items-center gap-2 border-be border-terminal-border bg-background/60 px-3.5 py-2.5 font-mono text-xs text-terminal-muted">
            <span
              className={`size-2 rounded-full ${isScanning ? "bg-primary motion-safe:animate-pulse" : "bg-status-ok"}`}
              aria-hidden="true"
            />
            <span data-files-status="">
              {isScanning
                ? `Isolating ${Math.min(verifiedCount + 1, ISOLATED_FILES.length)} of ${ISOLATED_FILES.length}`
                : `${ISOLATED_FILES.length} local files isolated`}
            </span>
          </div>
          <ul className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,11.5rem),1fr))] gap-2.5 p-3">
            {ISOLATED_FILES.map((file, idx) => {
              const done = idx < verifiedCount
              const active = idx === verifiedCount && isScanning
              return (
                <li
                  key={file.name}
                  className={`relative flex items-center gap-2.5 overflow-clip rounded-lg border px-3 py-2.5 transition-all duration-200 ${
                    active
                      ? "border-primary/60 bg-primary/10"
                      : done
                        ? "border-terminal-border bg-card/55"
                        : "border-terminal-border/50 bg-card/30 opacity-55"
                  }`}
                >
                  <img
                    src={file.icon}
                    alt=""
                    width={20}
                    height={20}
                    className={file.invert ? "size-5 shrink-0 brightness-0 invert" : "size-5 shrink-0"}
                  />
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate font-mono text-xs font-medium text-foreground">{file.name}</span>
                    <span className="truncate font-mono text-[11px] text-terminal-muted">{file.kind}</span>
                  </span>
                  <CheckCircleIcon
                    className={`size-4 shrink-0 transition-transform duration-200 ${
                      done ? "scale-100 text-status-ok" : "scale-75 text-terminal-muted/30"
                    }`}
                    weight="fill"
                  />
                  <span
                    aria-hidden="true"
                    className={`pointer-events-none absolute inset-x-0 inset-be-0 h-[1.5px] origin-left bg-primary transition-transform duration-300 ${
                      active ? "scale-x-75" : done ? "scale-x-100 bg-status-ok/50" : "scale-x-0"
                    }`}
                  />
                </li>
              )
            })}
          </ul>
        </div>
      </CardContent>
    </Card>
  )
}
