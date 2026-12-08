# ADM — Clean-Room Multi-Segment Download Manager (Rust Workspace)

An educational, production-structured download manager inspired by IDM's core engineering architecture, built as a 7-crate Rust workspace + Chrome/Edge Manifest V3 browser extension.

## Workspace Layout

- **`crates/adm-core`** — Dynamic Segmentation Work-Stealing Engine
  - `GET Range: bytes=0-0` + `Accept-Encoding: identity` probe with RFC 5987 `Content-Disposition` filename decoding & `If-Range` (`ETag`/`Last-Modified`) validation
  - `DynamicSegmentScheduler`: dynamically bisects the active segment with the largest remaining byte count (4 KiB page-aligned) so fast workers steal work from slow connections without reconnecting victims
  - Preallocated random-access positional disk writes (`seek_write` on Windows / `write_at` on Unix) — zero lock contention and no final file-concat copy
  - Crash-safe atomic `.adm.json` checkpoints + smooth async Token-Bucket rate limiter
- **`crates/adm-media`** — HLS / DASH Parser & Pure-Rust Lossless Remux Pipeline
  - RFC 8216 HLS Master/Media M3U8 parser + `#EXT-X-KEY` AES-128-CBC decryptor + `#EXT-X-MAP` init segment support
  - MPEG-DASH `.mpd` XML parser (`SegmentTemplate` with `$RepresentationID$`/`$Number$`/`$Time$`, `SegmentTimeline`, `SegmentList`, `BaseURL`)
  - **Pure-Rust MPEG-TS → MP4 Lossless Remuxer** (`ts_to_mp4.rs`, zero FFmpeg required): PAT/PMT/PES demux → H.264 Annex-B to AVCC + SPS Exp-Golomb dimension parsing + ADTS AAC to `mp4a`/`esds` → faststart `ftyp` + `moov` + `mdat`
  - **Pure-Rust ISO-BMFF (fMP4) Video+Audio Muxer** (`mp4_mux.rs`, zero FFmpeg required): merges DASH video+audio fMP4 tracks with rewritten `tkhd`/`trex`/`tfhd` IDs
  - Optional FFmpeg `-c copy -movflags +faststart` fallback for exotic containers
- **`crates/adm-store`** — SQLite3 Task Persistence (`rusqlite` bundled, WAL mode)
  - Persists download tasks, categories, headers, progress, and dynamic split counts at `%LOCALAPPDATA%\ADM\adm.db`, with automatic crash recovery (`downloading` → `paused`)
- **`crates/adm-ipc`** — Shared Dual-Channel Wire Protocol & Framing
  - Unified JSON `Envelope` with `seq` / `reply_to` async correlation, live segment snapshots, Pause/Resume/Delete commands
  - Chrome Native Messaging 4-byte LE length-prefixed framing (`framing.rs`) + local bearer token & Extension Origin check (`auth.rs`)
- **`crates/adm-daemon`** — Headless Desktop Daemon & CLI (`serve`, `download`, `media`, `install-native-host`)
  - Serves both local WebSocket (`ws://127.0.0.1:17890`) and Windows Named Pipe (`\\.\pipe\adm-ipc-v1`)
- **`crates/adm-native-host`** — Chrome/Edge Native Messaging Host (`com.adm.downloader`)
  - Bridges browser `stdin/stdout` to `adm-daemon`'s Named Pipe and auto-launches `adm-daemon.exe serve` if not running
- **`crates/adm-gui`** — Native Lightweight Desktop GUI (`eframe` / `egui`)
  - IDM-style category sidebar, task table, Add URL / Add HLS-DASH modals, Pause/Resume/Delete, global speed limiter, **live multi-segment work-stealing visualizer bar**, and embedded WebSocket + Named Pipe + SQLite backend
- **`extension/`** — Chrome/Edge Manifest V3 Extension
  - Dual-channel transport (WebSocket primary → Native Messaging fallback)
  - MV3 download interception (`downloads.onCreated` pause → `onDeterminingFilename` offer + cookies → `cancel` or `resume`, plus Hold-Alt bypass)
  - Page MAIN-world `fetch` (`Response.clone()` / `ReadableStream.tee()`) + `XMLHttpRequest` non-destructive HLS/DASH manifest sniffer

## Quick Start

```powershell
# Build and run all unit + integration tests (including FFmpeg-verified pure-Rust TS->MP4!)
cargo test --workspace

# 1) Launch native desktop GUI (embeds SQLite + WebSocket :17890 + Named Pipe for Chrome extension)
cargo run -p adm-gui

# 2) Or run headless daemon
cargo run -p adm-daemon -- serve

# 3) Direct multi-connection dynamic work-stealing CLI download
cargo run -p adm-daemon -- download "https://example.com/file.zip" -o ".\file.zip" -c 8

# 4) Download & losslessly remux HLS (.m3u8) or DASH (.mpd) (pure-Rust native backend!)
cargo run -p adm-daemon -- media "https://example.com/master.m3u8" -o ".\video.mp4" --backend native

# 5) Load `extension/` as an unpacked extension in Chrome/Edge, then register Native Host:
cargo run -p adm-daemon -- install-native-host --extension-id "<YOUR_EXTENSION_ID>"
```
