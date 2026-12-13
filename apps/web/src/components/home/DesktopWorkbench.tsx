import {
  ArrowCounterClockwiseIcon,
  CheckCircleIcon,
  FileArchiveIcon,
  FilmStripIcon,
  HardDrivesIcon,
  SplitHorizontalIcon,
  TerminalWindowIcon,
} from "@phosphor-icons/react"
import { cn } from "cn"
import { useRef, useState } from "react"

import { ensureGsapRegistered, Flip, gsap, useGSAP } from "../../lib/gsap"
import { useI18n } from "../../lib/i18n/context"
import { Badge } from "../ui/badge"
import { Button } from "../ui/button"

interface SegmentSlice {
  id: string
  startPct: number
  endPct: number
  donePct: number
  speed: string
  tone: "ok" | "warn" | "steal"
}

interface WorkbenchTask {
  id: string
  filename: string
  host: string
  protocol: string
  size: string
  rate: string
  statusZh: string
  statusEn: string
  canSteal?: boolean
  segments: SegmentSlice[]
  stolenSegments?: SegmentSlice[]
  logs: string[]
  stolenLogs?: string[]
}

const TASKS: [WorkbenchTask, ...WorkbenchTask[]] = [
  {
    id: "iso",
    filename: "linux-6.12-arm64.tar.xz",
    host: "cdn.kernel.org",
    protocol: "HTTP/2 · 8 conn",
    size: "148.4 MB",
    rate: "54.5 MB/s",
    statusZh: "动态窃取中",
    statusEn: "Work-stealing",
    canSteal: true,
    segments: [
      { id: "W1", startPct: 0, endPct: 25, donePct: 25, speed: "DONE", tone: "ok" },
      { id: "W2", startPct: 25, endPct: 50, donePct: 49, speed: "18.2 MB/s", tone: "ok" },
      { id: "W3", startPct: 50, endPct: 75, donePct: 56, speed: "1.4 MB/s", tone: "warn" },
      { id: "W4", startPct: 75, endPct: 100, donePct: 98, speed: "17.9 MB/s", tone: "ok" },
    ],
    stolenSegments: [
      { id: "W1", startPct: 0, endPct: 25, donePct: 25, speed: "DONE", tone: "ok" },
      { id: "W2", startPct: 25, endPct: 50, donePct: 50, speed: "DONE", tone: "ok" },
      { id: "W3", startPct: 50, endPct: 65.5, donePct: 62, speed: "1.4 MB/s", tone: "warn" },
      { id: "W1→Steal", startPct: 65.5, endPct: 75, donePct: 74.5, speed: "19.6 MB/s", tone: "steal" },
      { id: "W4", startPct: 75, endPct: 100, donePct: 100, speed: "DONE", tone: "ok" },
    ],
    logs: [
      "probe   GET Range: bytes=0-0 -> 206 Partial Content (If-Range ETag verified)",
      "alloc   positional write_at preallocated 155,608,678 bytes (4 KiB aligned)",
      "sched   detected slow tail on W3 (1.4 MB/s), W1 completed [0..25%]",
      "ckpt    atomic checkpoint written -> linux-6.12-arm64.tar.xz.adm.json",
    ],
    stolenLogs: [
      "sched   W1 stole [65.5%..75.0%] from W3 on 4 KiB boundary (0 sockets dropped)",
      "worker  W1->Steal running at 19.6 MB/s | overall progress 96.4%",
      "ckpt    atomic checkpoint updated -> linux-6.12-arm64.tar.xz.adm.json",
      "hash    streaming SHA-256 verification armed for completion",
    ],
  },
  {
    id: "hls",
    filename: "Studio Talk - 2026 Keynote.mp4",
    host: "douyin.com",
    protocol: "HLS AES-128 · native",
    size: "412.0 MB",
    rate: "28.4 MB/s",
    statusZh: "纯 Rust 封装",
    statusEn: "Native remux",
    segments: [
      { id: "TS 01-60", startPct: 0, endPct: 50, donePct: 50, speed: "AES-128 OK", tone: "ok" },
      { id: "TS 61-120", startPct: 50, endPct: 100, donePct: 92, speed: "ts_to_mp4", tone: "steal" },
    ],
    logs: [
      "plugin  builtin.douyin (oxc + boa_engine) enriched filename in 5 ms",
      "media   parsed RFC 8216 M3U8 (120 segments, #EXT-X-KEY AES-128-CBC)",
      "remux   pure-Rust ts_to_mp4 streaming H.264 + AAC -> MP4 (0 FFmpeg calls)",
      "verify  moov +faststart atom written cleanly",
    ],
  },
  {
    id: "dash",
    filename: "4k-architecture-review.mp4",
    host: "cdn.video.example",
    protocol: "DASH fMP4 A+V",
    size: "680.2 MB",
    rate: "36.1 MB/s",
    statusZh: "音视频合流",
    statusEn: "fMP4 muxing",
    segments: [
      { id: "Video 2160p", startPct: 0, endPct: 70, donePct: 70, speed: "HEVC OK", tone: "ok" },
      { id: "Audio AAC", startPct: 70, endPct: 100, donePct: 100, speed: "Merged", tone: "ok" },
    ],
    logs: [
      "media   parsed MPEG-DASH MPD (SegmentTimeline + sidx byte-range)",
      "mux     adm-media::mp4_mux interleaved tfdt and rewrote track IDs",
      "verify  playable MP4 verified without external FFmpeg binary",
    ],
  },
  {
    id: "zip",
    filename: "wasmtime-v51.0-aarch64.zip",
    host: "github.com",
    protocol: "Remote ZIP Preview",
    size: "24.6 MB",
    rate: "Verified",
    statusZh: "已校验 SHA-256",
    statusEn: "SHA-256 verified",
    segments: [{ id: "ZIP EOCD + CD", startPct: 0, endPct: 100, donePct: 100, speed: "14 entries", tone: "ok" }],
    logs: [
      "preview read HTTP tail Range for ZIP Central Directory (14 entries listed)",
      "verify  SHA-256 matched ee9052f4cc2814924a356cb22fb1fd79",
      "hook    after_download passed 0 sensitive permissions",
    ],
  },
]

export function DesktopWorkbench() {
  const { locale } = useI18n()
  const workbenchRef = useRef<HTMLDivElement>(null)
  const flipStateRef = useRef<ReturnType<typeof Flip.getState> | null>(null)
  const [selectedId, setSelectedId] = useState<string>("iso")
  const [bisected, setBisected] = useState(false)

  const activeTask = TASKS.find((item) => item.id === selectedId) ?? TASKS[0]
  const activeSegments =
    activeTask.canSteal && bisected && activeTask.stolenSegments ? activeTask.stolenSegments : activeTask.segments
  const activeLogs = activeTask.canSteal && bisected && activeTask.stolenLogs ? activeTask.stolenLogs : activeTask.logs

  const overallPct = Math.round(activeSegments.reduce((acc, seg) => acc + Math.max(0, seg.donePct - seg.startPct), 0))

  // FLIP layout animation on segment bisection + staggered terminal lines on task switch
  useGSAP(
    () => {
      ensureGsapRegistered()
      const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches

      if (flipStateRef.current) {
        const savedState = flipStateRef.current
        flipStateRef.current = null
        if (!reduced) {
          Flip.from(savedState, {
            duration: 0.48,
            ease: "power3.inOut",
            scale: true,
            onEnter: (elements) =>
              gsap.fromTo(
                elements,
                { autoAlpha: 0, scaleX: 0.4, transformOrigin: "right center" },
                { autoAlpha: 1, scaleX: 1, duration: 0.42, ease: "power3.out" },
              ),
          })
        }
      }

      if (!reduced) {
        gsap.fromTo(
          "[data-wb-log]",
          { autoAlpha: 0, x: -8 },
          { autoAlpha: 1, x: 0, duration: 0.34, stagger: 0.055, ease: "power2.out", overwrite: "auto" },
        )
      }
    },
    { scope: workbenchRef, dependencies: [selectedId, bisected] },
  )

  function handleToggleSteal() {
    ensureGsapRegistered()
    if (workbenchRef.current) {
      const targets = workbenchRef.current.querySelectorAll("[data-flip-seg]")
      if (targets.length > 0) {
        flipStateRef.current = Flip.getState(targets)
      }
    }
    setBisected((prev) => !prev)
  }

  return (
    <div
      ref={workbenchRef}
      className="overflow-hidden rounded-md border border-border bg-card shadow-2xl"
    >
      {/* Window chrome */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-muted/60 px-4 py-3">
        <div className="flex items-center gap-2">
          <span className="flex items-center gap-1.5" aria-hidden="true">
            <span className="size-2.5 rounded-full bg-border" />
            <span className="size-2.5 rounded-full bg-border" />
            <span className="size-2.5 rounded-full bg-border" />
          </span>
          <span className="ml-2 font-mono text-xs font-medium text-foreground">adm-desktop · ws://127.0.0.1:17890</span>
        </div>
        <div className="flex items-center gap-2">
          <Badge variant="secondary" className="font-mono">
            Dioxus 0.7
          </Badge>
          <Badge variant="outline" className="font-mono tabular-nums">
            {overallPct}%
          </Badge>
        </div>
      </div>

      {/* Two-pane workbench */}
      <div className="grid lg:grid-cols-12">
        <div className="flex flex-col border-b border-border lg:col-span-5 lg:border-r lg:border-b-0">
          <div className="flex items-center justify-between border-b border-border px-4 py-2.5 text-xs text-muted-foreground">
            <span>{locale === "zh-CN" ? "活动任务队列（点击切换检查器）" : "Active tasks (select to inspect)"}</span>
            <span className="font-mono">4</span>
          </div>
          <div className="flex flex-col divide-y divide-border">
            {TASKS.map((task) => {
              const isSelected = task.id === activeTask.id
              return (
                <button
                  key={task.id}
                  type="button"
                  onClick={() => setSelectedId(task.id)}
                  className={cn(
                    "flex items-start justify-between gap-3 px-4 py-3.5 text-left transition-colors hover:bg-muted/60",
                    isSelected ? "bg-accent" : "bg-transparent",
                  )}
                >
                  <div className="flex min-w-0 items-start gap-2.5">
                    <span className="mt-0.5 text-primary">
                      {task.id === "iso" ? (
                        <HardDrivesIcon className="size-4" weight="duotone" />
                      ) : task.id === "zip" ? (
                        <FileArchiveIcon className="size-4" weight="duotone" />
                      ) : (
                        <FilmStripIcon className="size-4" weight="duotone" />
                      )}
                    </span>
                    <div className="flex min-w-0 flex-col gap-0.5">
                      <span className="truncate text-sm font-medium text-foreground">{task.filename}</span>
                      <span className="truncate font-mono text-xs text-muted-foreground">
                        {task.host} · {task.protocol}
                      </span>
                    </div>
                  </div>
                  <div className="flex shrink-0 flex-col items-end gap-0.5">
                    <span className="font-mono text-xs font-medium text-foreground tabular-nums">{task.rate}</span>
                    <span className="text-xs text-muted-foreground">
                      {locale === "zh-CN" ? task.statusZh : task.statusEn}
                    </span>
                  </div>
                </button>
              )
            })}
          </div>
        </div>

        <div className="flex flex-col justify-between gap-5 p-5 sm:p-6 lg:col-span-7">
          <div className="flex flex-col gap-3.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-col gap-0.5">
                <span className="font-display text-base font-medium text-foreground">{activeTask.filename}</span>
                <span className="font-mono text-xs text-muted-foreground">
                  {activeTask.size} · {activeTask.protocol}
                </span>
              </div>

              {activeTask.canSteal ? (
                <Button size="sm" variant={bisected ? "outline" : "default"} onClick={handleToggleSteal}>
                  {bisected ? (
                    <ArrowCounterClockwiseIcon data-icon="inline-start" />
                  ) : (
                    <SplitHorizontalIcon data-icon="inline-start" />
                  )}
                  {bisected
                    ? locale === "zh-CN"
                      ? "重置分段"
                      : "Reset segments"
                    : locale === "zh-CN"
                      ? "模拟二分窃取"
                      : "Simulate work-stealing"}
                </Button>
              ) : (
                <Badge variant="secondary">
                  <CheckCircleIcon data-icon="inline-start" weight="duotone" />
                  {locale === "zh-CN" ? activeTask.statusZh : activeTask.statusEn}
                </Badge>
              )}
            </div>

            {/* FLIP-animated segment progress strip */}
            <div className="flex h-9 w-full overflow-hidden rounded-md border border-border bg-terminal">
              {activeSegments.map((seg) => {
                const widthPct = seg.endPct - seg.startPct
                const filledRatio = widthPct > 0 ? Math.min(100, ((seg.donePct - seg.startPct) / widthPct) * 100) : 0
                const toneBg =
                  seg.tone === "steal" ? "bg-status-steal" : seg.tone === "warn" ? "bg-status-warn" : "bg-status-ok"

                return (
                  <div
                    key={seg.id}
                    data-flip-seg=""
                    data-flip-id={seg.id}
                    style={{ width: `${widthPct}%` }}
                    className="relative h-full border-r border-terminal last:border-r-0"
                  >
                    <div style={{ width: `${filledRatio}%` }} className={cn("h-full", toneBg)} />
                    <span
                      className={cn(
                        "pointer-events-none absolute inset-0 flex items-center justify-center font-mono text-xs font-medium",
                        filledRatio >= 55 ? "text-terminal" : "text-terminal-foreground",
                      )}
                    >
                      {seg.id}
                    </span>
                  </div>
                )
              })}
            </div>

            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              {activeSegments.map((seg) => (
                <div
                  key={seg.id}
                  data-flip-seg=""
                  data-flip-id={`card-${seg.id}`}
                  className="flex flex-col gap-1 rounded-md border border-border bg-muted/50 px-2.5 py-2"
                >
                  <div className="flex items-center justify-between gap-1">
                    <span className="font-mono text-xs font-medium text-foreground">{seg.id}</span>
                    <span className="font-mono text-xs text-muted-foreground tabular-nums">{seg.speed}</span>
                  </div>
                  <span className="font-mono text-xs text-muted-foreground tabular-nums">
                    {seg.startPct}%–{seg.endPct}%
                  </span>
                </div>
              ))}
            </div>
          </div>

          <div className="rounded-lg border border-terminal-border bg-terminal p-4 text-terminal-foreground">
            <div className="mb-2 flex items-center gap-2 font-mono text-xs text-terminal-muted">
              <TerminalWindowIcon className="size-3.5 text-primary" weight="duotone" />
              <span>adm-daemon inspector</span>
            </div>
            <div className="flex flex-col gap-1.5 font-mono text-xs leading-relaxed">
              {activeLogs.map((line) => (
                <div key={line} data-wb-log="" className="truncate">
                  <span className="text-primary">$</span> {line}
                </div>
              ))}
            </div>
          </div>
        </div>
      </div>
    </div>
  )
}
