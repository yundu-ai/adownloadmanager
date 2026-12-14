export interface SegmentSlice {
  id: string
  shortId: string
  startPct: number
  endPct: number
  donePct: number
  speed: string
  tone: "ok" | "warn" | "steal"
}

export interface WorkbenchTask {
  id: string
  tag: string
  tone: string
  filename: string
  host: string
  protocol: string
  size: string
  rate: string
  status: string
  canSteal?: boolean
  segments: SegmentSlice[]
  stolenSegments?: SegmentSlice[]
  logs: string[]
  stolenLogs?: string[]
}

export const WORKBENCH_TASKS: [WorkbenchTask, ...WorkbenchTask[]] = [
  {
    id: "iso",
    tag: "XZ",
    tone: "1",
    filename: "linux-6.12-arm64.tar.xz",
    host: "cdn.kernel.org",
    protocol: "HTTP/2 · 8 conn",
    size: "148.4 MB",
    rate: "54.5 MB/s",
    status: "Stealing",
    canSteal: true,
    segments: [
      { id: "W1", shortId: "W1", startPct: 0, endPct: 25, donePct: 25, speed: "DONE", tone: "ok" },
      { id: "W2", shortId: "W2", startPct: 25, endPct: 50, donePct: 49, speed: "18.2 MB/s", tone: "ok" },
      { id: "W3", shortId: "W3", startPct: 50, endPct: 75, donePct: 56, speed: "1.4 MB/s", tone: "warn" },
      { id: "W4", shortId: "W4", startPct: 75, endPct: 100, donePct: 98, speed: "17.9 MB/s", tone: "ok" },
    ],
    stolenSegments: [
      { id: "W1", shortId: "W1", startPct: 0, endPct: 25, donePct: 25, speed: "DONE", tone: "ok" },
      { id: "W2", shortId: "W2", startPct: 25, endPct: 50, donePct: 50, speed: "DONE", tone: "ok" },
      { id: "W3", shortId: "W3", startPct: 50, endPct: 65.5, donePct: 62, speed: "1.4 MB/s", tone: "warn" },
      { id: "W1→Steal", shortId: "W1*", startPct: 65.5, endPct: 75, donePct: 74.5, speed: "19.6 MB/s", tone: "steal" },
      { id: "W4", shortId: "W4", startPct: 75, endPct: 100, donePct: 100, speed: "DONE", tone: "ok" },
    ],
    logs: [
      "probe  GET bytes=0-0 -> 206 OK",
      "alloc  preallocated 148.4 MB (4 KiB)",
      "sched  slow tail on W3 (1.4 MB/s)",
      "ckpt   saved .adm.json checkpoint",
    ],
    stolenLogs: [
      "sched  W1 bisected W3 at 65.5% (4 KiB)",
      "worker W1->Steal at 19.6 MB/s (96.4%)",
      "ckpt   atomic .adm.json updated",
      "hash   streaming SHA-256 armed",
    ],
  },
  {
    id: "hls",
    tag: "TS",
    tone: "2",
    filename: "Studio Talk - 2026 Keynote.mp4",
    host: "douyin.com",
    protocol: "HLS AES-128 · native",
    size: "412.0 MB",
    rate: "28.4 MB/s",
    status: "Remuxing",
    segments: [
      { id: "TS 01-60", shortId: "TS 1", startPct: 0, endPct: 50, donePct: 50, speed: "AES-128 OK", tone: "ok" },
      { id: "TS 61-120", shortId: "TS 2", startPct: 50, endPct: 100, donePct: 92, speed: "ts_to_mp4", tone: "steal" },
    ],
    logs: [
      "plugin builtin.douyin (oxc + boa_engine) enriched filename in 5 ms",
      "media  parsed RFC 8216 M3U8 (120 segments, #EXT-X-KEY AES-128-CBC)",
      "remux  pure-Rust ts_to_mp4 streaming H.264 + AAC -> MP4 (0 FFmpeg calls)",
      "verify moov +faststart atom relocated cleanly",
    ],
  },
  {
    id: "dash",
    tag: "4K",
    tone: "3",
    filename: "4k-architecture-review.mp4",
    host: "media.internal",
    protocol: "DASH fMP4 A+V",
    size: "680.2 MB",
    rate: "36.1 MB/s",
    status: "Muxing",
    segments: [
      { id: "Video 2160p", shortId: "2160p", startPct: 0, endPct: 70, donePct: 70, speed: "HEVC OK", tone: "ok" },
      { id: "Audio AAC", shortId: "AAC", startPct: 70, endPct: 100, donePct: 100, speed: "Merged", tone: "ok" },
    ],
    logs: [
      "media  parsed MPEG-DASH MPD (SegmentTimeline + sidx byte-range)",
      "mux    adm-media::mp4_mux interleaved tfdt and rewrote track IDs",
      "verify playable MP4 verified with zero external FFmpeg binary",
      "ckpt   atomic checkpoint flushed cleanly",
    ],
  },
  {
    id: "zip",
    tag: "ZP",
    tone: "4",
    filename: "wasmtime-v51.0-aarch64.zip",
    host: "github.com",
    protocol: "Remote ZIP Preview",
    size: "24.6 MB",
    rate: "Verified",
    status: "Done",
    segments: [
      {
        id: "ZIP EOCD + CD",
        shortId: "ZIP CD",
        startPct: 0,
        endPct: 100,
        donePct: 100,
        speed: "14 entries",
        tone: "ok",
      },
    ],
    logs: [
      "preview read HTTP tail Range for ZIP Central Directory (14 entries listed)",
      "verify  SHA-256 matched ee9052f4cc2814924a356cb22fb1fd79",
      "hook    after_download passed 0 sensitive permissions",
      "store   task archived to SQLite WAL completed view",
    ],
  },
]

export const WORKBENCH_QUEUE_TAIL = [
  { tag: "GZ", tone: "5", name: "rust-1.86.0-arm64-darwin.tar.gz", sub: "static.rust-lang.org · 8 conn", age: "Done" },
  { tag: "MP", tone: "1", name: "design-systems-2026-panel.mp4", sub: "HLS 1080p · ts_to_mp4", age: "Done" },
] as const
