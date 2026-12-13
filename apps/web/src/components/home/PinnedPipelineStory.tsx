import {
  BrowsersIcon,
  CheckCircleIcon,
  FileArchiveIcon,
  FilmStripIcon,
  FolderLockIcon,
  SplitHorizontalIcon,
} from "@phosphor-icons/react"
import { cn } from "cn"
import { useRef, useState } from "react"

import { ensureGsapRegistered, gsap, ScrollTrigger, useGSAP } from "../../lib/gsap"
import { useI18n } from "../../lib/i18n/context"

interface PipelineAct {
  id: string
  tab: string
  titleZh: string
  descZh: string
  titleEn: string
  descEn: string
  command: string
  statusBadge: string
  metrics: Array<{ k: string; v: string }>
  logs: string[]
}

const ACTS: [PipelineAct, ...PipelineAct[]] = [
  {
    id: "probe",
    tab: "01 Probe",
    titleZh: "探针协商与智能命名",
    descZh: "先行 bytes=0-0 探针校验 ETag，同时由 TS 沙箱插件 5ms 内清洗出规范文件名。",
    titleEn: "Range probe & plugin naming",
    descEn: "Verifies If-Range ETag headers while sandboxed plugins extract clean filenames in 5 ms.",
    command: "GET Range: bytes=0-0 · plugin: builtin.douyin (oxc + boa)",
    statusBadge: "206 Partial Content",
    metrics: [
      { k: "Filename", v: "Studio Talk - 2026 Keynote.mp4" },
      { k: "If-Range ETag", v: "\"9a8f-62c1e0\" verified" },
      { k: "Content-Length", v: "412,038,144 bytes" },
    ],
    logs: [
      "probe   Accept-Encoding: identity -> 206 Partial Content (42 ms)",
      "plugin  builtin.douyin matched host douyin.com (0 sensitive perms)",
      "alloc   preallocated 412 MB positional write handle (4 KiB aligned)",
    ],
  },
  {
    id: "steal",
    tab: "02 Steal",
    titleZh: "8 路动态工作窃取",
    descZh: "快连接跑完后自动按 4 KiB 页对齐二分接管慢连接剩余尾段，全程不断开原连接。",
    titleEn: "Dynamic work-stealing",
    descEn: "Idle workers bisect the slowest active segment on 4 KiB boundaries with zero socket drops.",
    command: "DynamicSegmentScheduler · 8 concurrent workers · 54.5 MB/s",
    statusBadge: "W1 → Steal W3 tail",
    metrics: [
      { k: "Bisect boundary", v: "4 KiB page-aligned" },
      { k: "Victim socket", v: "kept alive (0 reconnects)" },
      { k: "Checkpoint", v: "atomic .adm.json" },
    ],
    logs: [
      "sched   W1 finished [0..25%], scanning largest remaining range",
      "sched   bisected W3 tail [65.5%..75.0%] -> assigned to W1 (19.6 MB/s)",
      "limit   token-bucket rate limiter steady at 54.5 MB/s",
    ],
  },
  {
    id: "remux",
    tab: "03 Remux",
    titleZh: "纯 Rust 无损封装 MP4",
    descZh: "原生解析 HLS AES-128 与 MPEG-DASH，ts_to_mp4 与 fMP4 合流零 FFmpeg 依赖。",
    titleEn: "Pure-Rust HLS / DASH remux",
    descEn: "Native MPEG-TS to MP4 and fMP4 A/V muxers produce faststart MP4 with zero FFmpeg.",
    command: "adm-daemon media master.m3u8 -f keynote.mp4 --backend native",
    statusBadge: "0 FFmpeg calls",
    metrics: [
      { k: "HLS Decryption", v: "AES-128-CBC (120 segs)" },
      { k: "Muxer", v: "adm-media::ts_to_mp4" },
      { k: "Container", v: "H.264 + AAC · moov +faststart" },
    ],
    logs: [
      "media   parsed RFC 8216 M3U8 + #EXT-X-MAP init segment",
      "remux   streaming TS demux -> MP4 moov atom relocated (148 ms)",
      "sub     normalized bilingual .srt sidecar timeline",
    ],
  },
  {
    id: "mv3",
    tab: "04 Capture",
    titleZh: "五浏览器 MV3 双通道",
    descZh: "一份零依赖扩展覆盖 Chrome、Edge、Brave、Opera 与 Firefox，断连自动降级本地套接字。",
    titleEn: "5-browser MV3 dual-channel",
    descEn: "One extension covers Chrome, Edge, Brave, Opera and Firefox with Native Messaging fallback.",
    command: "ws://127.0.0.1:17890 (Bearer + Origin) -> adm-native-host",
    statusBadge: "5 Browsers · MV3",
    metrics: [
      { k: "Primary IPC", v: "WebSocket + Bearer token" },
      { k: "Fallback IPC", v: "Named Pipe / Unix Socket" },
      { k: "Hotkeys", v: "Hold Alt bypass · Alt+Shift force" },
    ],
    logs: [
      "ext     Shadow DOM media panel detected 2160p DASH + 1080p HLS",
      "cookie  one-click session cookie sync attached to offer",
      "ipc     correlated JSON envelope seq=42 acknowledged in 2 ms",
    ],
  },
  {
    id: "portable",
    tab: "05 Verify",
    titleZh: "便携隔离与流式校验",
    descZh: "放置空 portable.flag 即可单目录隔离数据库与插件，下载完成自动核验 SHA-256。",
    titleEn: "Portable Mode & SHA-256",
    descEn: "Drop an empty portable.flag to isolate SQLite and plugins locally, verified by SHA-256.",
    command: "./adm-desktop --data-dir ./data · portable.flag active",
    statusBadge: "SHA-256 Verified",
    metrics: [
      { k: "Data isolation", v: "./data/adm.db (SQLite WAL)" },
      { k: "Plugins dir", v: "./data/plugins/<plugin-id>/" },
      { k: "Digest", v: "ee9052f4cc281492…000e15" },
    ],
    logs: [
      "store   WAL checkpoint committed, zero writes to OS user dirs",
      "hash    SHA-256 digest matched release manifest",
      "done    task completed -> saved to ./data/downloads/keynote.mp4",
    ],
  },
]

const ACT_ICONS = [
  FileArchiveIcon,
  SplitHorizontalIcon,
  FilmStripIcon,
  BrowsersIcon,
  FolderLockIcon,
]

export function PinnedPipelineStory() {
  const { locale } = useI18n()
  const wrapperRef = useRef<HTMLDivElement>(null)
  const stageRef = useRef<HTMLDivElement>(null)
  const [activeIndex, setActiveIndex] = useState(0)

  // Desktop GSAP ScrollTrigger pin that smoothly steps through the 5 pipeline acts on scroll
  useGSAP(
    () => {
      ensureGsapRegistered()
      const mm = gsap.matchMedia()
      mm.add(
        {
          isDesktop: "(min-width: 1024px) and (prefers-reduced-motion: no-preference)",
        },
        (context) => {
          if (!context.conditions?.isDesktop || !wrapperRef.current || !stageRef.current) {
            return
          }
          ScrollTrigger.create({
            trigger: stageRef.current,
            start: "top 72px",
            end: "+=2000",
            pin: true,
            pinSpacing: true,
            scrub: 0.4,
            onUpdate: (self) => {
              const idx = Math.min(ACTS.length - 1, Math.floor(self.progress * ACTS.length))
              setActiveIndex((prev) => (prev === idx ? prev : idx))
            },
          })
        },
        wrapperRef,
      )
      return () => mm.revert()
    },
    { scope: wrapperRef },
  )

  // Crisp subtle transition when act changes
  useGSAP(
    () => {
      ensureGsapRegistered()
      const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
      if (reduced) {
        return
      }
      gsap.fromTo(
        "[data-act-animate]",
        { autoAlpha: 0, y: 10 },
        { autoAlpha: 1, y: 0, duration: 0.32, stagger: 0.045, ease: "power2.out", overwrite: "auto" },
      )
    },
    { scope: stageRef, dependencies: [activeIndex] },
  )

  const current = ACTS[activeIndex] ?? ACTS[0]
  const ActiveIcon = ACT_ICONS[activeIndex] ?? SplitHorizontalIcon

  return (
    <section id="pipeline" className="border-t border-border">
      {/* Section headline header inside continuous architectural frame */}
      <div className="arch-frame arch-crosshair mx-auto max-w-[1320px] px-6 py-16 sm:px-10 sm:py-20">
        <div className="flex flex-col justify-between gap-6 lg:flex-row lg:items-end">
          <h2 className="text-4xl leading-[1.02] font-medium tracking-[-0.045em] text-foreground sm:text-6xl">
            {locale === "zh-CN" ? "从链接到校验落盘" : "From URL to verified file"}
          </h2>
          <p className="max-w-sm text-sm leading-relaxed text-muted-foreground lg:text-right">
            {locale === "zh-CN"
              ? "向下滚动或点击左侧步骤，查看 ADM 如何串联探针、动态窃取、无损封装与沙箱插件。"
              : "Scroll or select any stage to trace probing, work-stealing, native remuxing, and sandboxed plugins."}
          </p>
        </div>
      </div>

      {/* Pinned visual story stage */}
      <div ref={wrapperRef} className="border-t border-border bg-card/35">
        <div
          ref={stageRef}
          className="arch-frame mx-auto flex min-h-[calc(100svh-4.5rem)] max-w-[1320px] flex-col justify-center px-6 py-12 sm:px-10"
        >
          <div className="grid items-center gap-10 lg:grid-cols-12">
            {/* Left rail: 5 chapters with crisp vertical active bar */}
            <div className="flex flex-col gap-1 lg:col-span-4">
              {ACTS.map((act, idx) => {
                const isActive = idx === activeIndex
                return (
                  <button
                    key={act.id}
                    type="button"
                    onClick={() => setActiveIndex(idx)}
                    className={cn(
                      "relative flex flex-col gap-1 border-l-2 py-3.5 pl-5 text-left transition-colors",
                      isActive
                        ? "border-foreground text-foreground"
                        : "border-border text-muted-foreground/60 hover:border-muted-foreground hover:text-muted-foreground",
                    )}
                  >
                    <span className="text-base font-medium tracking-tight">
                      {locale === "zh-CN" ? act.titleZh : act.titleEn}
                    </span>
                    <span className="text-xs leading-relaxed">
                      {locale === "zh-CN" ? act.descZh : act.descEn}
                    </span>
                  </button>
                )
              })}
            </div>

            {/* Right: Minimalist monochrome desktop app preview window */}
            <div className="lg:col-span-8">
              <div className="overflow-hidden rounded-lg border border-border bg-background shadow-2xl">
                {/* Top app tab bar */}
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-card px-4 py-3">
                  <div className="flex items-center gap-2 font-mono text-xs text-muted-foreground">
                    <ActiveIcon className="size-4 text-foreground" weight="duotone" />
                    <span className="text-foreground">adm-desktop</span>
                    <span>·</span>
                    <span>{current.tab}</span>
                  </div>
                  <span className="rounded-xs border border-border bg-secondary px-2 py-0.5 font-mono text-[11px] text-foreground">
                    {current.statusBadge}
                  </span>
                </div>

                {/* Main dark window interior */}
                <div className="flex flex-col gap-6 p-5 sm:p-8">
                  <div data-act-animate="" className="flex flex-col gap-2">
                    <span className="font-mono text-xs text-muted-foreground">
                      $ {current.command}
                    </span>
                    <h3 className="text-2xl font-medium tracking-[-0.03em] text-foreground sm:text-3xl">
                      {locale === "zh-CN" ? current.titleZh : current.titleEn}
                    </h3>
                  </div>

                  {/* Act 2 special live visual bar; other acts show crisp telemetry grid */}
                  {current.id === "steal" ? (
                    <div data-act-animate="" className="flex flex-col gap-2">
                      <div className="flex h-10 overflow-hidden rounded-xs border border-border bg-terminal">
                        <span className="flex w-[25%] items-center justify-center border-r border-background bg-status-ok font-mono text-xs font-medium text-background">
                          W1 · 100%
                        </span>
                        <span className="flex w-[25%] items-center justify-center border-r border-background bg-status-ok font-mono text-xs font-medium text-background">
                          W2 · 100%
                        </span>
                        <span className="flex w-[16%] items-center justify-center border-r border-background bg-status-warn font-mono text-xs font-medium text-background">
                          W3
                        </span>
                        <span className="flex w-[14%] items-center justify-center border-r border-background bg-foreground font-mono text-xs font-medium text-background">
                          W1→Steal
                        </span>
                        <span className="flex w-[20%] items-center justify-center bg-status-ok font-mono text-xs font-medium text-background">
                          W4
                        </span>
                      </div>
                      <div className="flex justify-between font-mono text-[11px] text-muted-foreground">
                        <span>0%</span>
                        <span>4 KiB page-aligned bisection at 65.5%</span>
                        <span>100%</span>
                      </div>
                    </div>
                  ) : null}

                  {/* Three architectural telemetry cells */}
                  <div className="grid gap-px overflow-hidden rounded-xs border border-border bg-border sm:grid-cols-3">
                    {current.metrics.map((metric) => (
                      <div
                        key={metric.k}
                        data-act-animate=""
                        className="flex flex-col gap-1.5 bg-card p-4"
                      >
                        <span className="font-mono text-[11px] text-muted-foreground">
                          {metric.k}
                        </span>
                        <span className="truncate font-mono text-xs font-medium text-foreground">
                          {metric.v}
                        </span>
                      </div>
                    ))}
                  </div>

                  {/* Live daemon output stream */}
                  <div className="rounded-xs border border-border bg-terminal p-4 font-mono text-xs leading-relaxed">
                    <div className="flex flex-col gap-1.5">
                      {current.logs.map((line) => (
                        <div
                          key={line}
                          data-act-animate=""
                          className="flex items-start gap-2 text-terminal-foreground"
                        >
                          <CheckCircleIcon
                            className="mt-0.5 size-3.5 shrink-0 text-status-ok"
                            weight="fill"
                          />
                          <span className="truncate">{line}</span>
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  )
}
