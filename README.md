# ADM — Clean-Room Multi-Segment Download Manager

A cross-platform, IDM-inspired download manager built as a **pure-Rust workspace** (Ironside 0.7 GPU Desktop & Mobile UI + single-instance daemon/CLI + Native Messaging Host) paired with a **5-browser Manifest V3 extension** (Chrome, Edge, Brave, Opera, and Firefox).

## Architecture Overview

```text
Browser Extension (Chrome / Edge / Brave / Opera / Firefox — MV3)
   │  WebSocket primary (ws://127.0.0.1:17890, Bearer Token + Origin check)
   │  Native Messaging fallback (adm-native-host ⇄ Named Pipe / Unix Socket)
   ▼
adm-daemon (Single-instance Engine, Scheduler, Site Grabber, SQLite WAL Store)
   ▲
   │  WebSocket + Local Socket IPC (adm-ipc shared envelopes)
   ▼
adm-desktop (Pure-Rust Ironside 0.7 GPU Desktop GUI, Tray, Sub-Windows & Quick Update)
```

## Workspace Layout (8 Crates + Extension + Packaging)

- **`apps/desktop`** — Pure-Rust Desktop GUI (`ironside 0.7` GPU desktop)
  - Main task workbench (IDM-style category/queue/grabber sidebar, customizable toolbar, virtualized/filterable task table, drag-and-drop & clipboard monitor, right-hand inspector drawer with live multi-segment visualizer, connection table, checksum verification, and remote ZIP preview)
  - Dedicated secondary windows & modals: Download Offer confirmation, Duplicate URL modal, Live Progress window, Download Complete dialog, floating Drop Target, Batch Import/Export (`.ef2`, `.txt`, `.csv`, URL range patterns), Media Probe picker, Site Grabber 4-step wizard + results workbench, Multi-Queue Scheduler & Traffic Quota panel, Full Settings Center (General, Categories, Connection/Limits, Proxy/PAC, Site Logins, Site Rules, Sound/Antivirus presets, Browser Integration, Diagnostics)
  - System tray integration, built-in `en` / `zh-CN` i18n, Portable Mode isolation (including WebView data directory), and GitHub Releases Quick Update checks
- **`crates/adm-daemon`** — Single-Instance Background Daemon & Thin IPC CLI
  - Serves local WebSocket (`ws://127.0.0.1:17890`) and cross-platform Local Socket (Windows Named Pipe `\\.\pipe\adm-ipc-v1` / macOS & Linux Unix Domain Socket `adm-ipc-v1.sock`)
  - Manages download lifecycles, Download Offer probing, Address Refresh, Duplicate detection, Multi-Queue Scheduler & Synchronization Queues, Traffic Quota enforcement, Site Grabber crawler & mirror generator, Antivirus post-processing, and OS power/wake actions
  - CLI subcommands: `serve`, `download`, `media`, `queue`, `list`, `install-native-host`, `uninstall-native-host`, `autostart`, `diagnose`
- **`crates/adm-core`** — Dynamic Multi-Segment Work-Stealing Engine
  - `GET Range: bytes=0-0` + `Accept-Encoding: identity` probe with RFC 5987 `Content-Disposition` filename decoding, `If-Range` (`ETag`/`Last-Modified`) validation, and remote HTTP ZIP Central Directory preview
  - `DynamicSegmentScheduler`: dynamically bisects the active segment with the largest remaining byte count (4 KiB page-aligned) so fast workers steal work from slow connections without reconnecting victims
  - Preallocated positional random-access writes (`seek_write` / `write_at`), crash-safe atomic `.adm.json` checkpoints, smooth async Token-Bucket global & per-task rate limiter, HTTP Digest / NTLM / Negotiate auth, HTTP/SOCKS5 proxy + PAC evaluation (`boa_engine`), and FTP/FTPS segmented support
- **`crates/adm-media`** — HLS / DASH Parser, Live Recording & Pure-Rust Lossless Remuxer
  - RFC 8216 HLS Master/Media M3U8 parser, `#EXT-X-KEY` AES-128-CBC decryption, `#EXT-X-MAP` init segments, live stream recording, and MPEG-DASH `.mpd` parser (`SegmentTemplate`, `SegmentTimeline`, `SegmentList`, `SegmentBase`/`sidx`)
  - **Pure-Rust MPEG-TS → MP4 Lossless Remuxer** (`ts_to_mp4/`, zero FFmpeg required) and **Pure-Rust fMP4 Video+Audio Muxer** (`mp4_mux.rs`), plus optional FFmpeg `-c copy -movflags +faststart` fallback
- **`crates/adm-store`** — SQLite3 Persistence (`rusqlite` bundled, WAL mode)
  - Schema migrations and persistence for tasks, categories, queues, site rules, traffic quotas, settings, and Site Grabber projects/templates, with crash recovery (`downloading` → `paused`)
- **`crates/adm-ipc`** — Shared Dual-Channel Wire Protocol & Security
  - Correlated JSON `Envelope` (`seq` / `reply_to`), DTOs, `.ef2`/batch I/O parser, 4-byte LE Native Messaging framing (`framing.rs`), and bearer-token + Origin handshake verification (`auth.rs`)
- **`crates/adm-native-host`** — Browser Native Messaging Host (`com.adm.downloader`)
  - Bridges browser `stdin/stdout` to `adm-daemon`'s Local Socket, bootstraps the local bearer token, and auto-launches sibling `adm-daemon serve` when needed
- **`crates/kernel/adm-plugin`** — Microkernel Plugin Platform & Native CLI (ADR-0012 / ADR-0015)
  - Three-track isolated runtimes: **JS/TS** (`oxc` + `boa_engine`), **WebAssembly Component Model** (`wasmtime` + WASI p2 + WIT `0.1.0`/`0.2.0` with fuel, epoch, and 32 MiB `StoreLimits`, supporting Rust, C, C++, Go), and **JSON-RPC 2.0 over stdio Sidecar** (`$/progress`, `$/cancelRequest`)
  - Site-agnostic microkernel extension points (`capture`, `resolve_url`, `download_hooks`, `transfer_executor`, `subtitle_provider`), OSGi-style lifecycle & SemVer dependency resolution, isolated per-plugin KV store + `x-adm-secret` redaction, Service Registry & Event Bus, and deterministic `.admpkg` / SPDX 2.3 SBOM / TUF / SLSA supply-chain verification
  - CLI subcommands: `init --lang ts|js|rust|c|cpp|go|sidecar`, `validate`, `test`, `pack`, `verify-pkg`
- **`crates/adm-platform`** — Cross-Platform OS Abstraction (Windows / macOS / Linux)
  - Data paths & Portable Mode resolver, single-instance locks, sibling daemon/desktop spawning, Native Messaging manifest registration for 5 browsers, OS login autostart, notifications, wake timers, system power actions, and antivirus presets
- **`apps/extension/`** — 5-Browser Manifest V3 Extension (`dist/chromium/` & `dist/firefox/`)
  - Dual-channel transport (WebSocket primary → Native Messaging fallback), MV3 download interception with `Hold-Alt` bypass / `Alt+Shift` force-capture, POST body cache & Address Refresh capture, non-destructive HLS/DASH manifest sniffer with floating Shadow DOM Media Panel, selection-bubble bulk link capture & picker, and one-click cookie sync
- **`packaging/`** — Cross-Platform Installers & Portable Bundles
  - Windows NSIS silent installer + Portable ZIP, macOS `ADM.app` + `.dmg`, Linux `.deb` + `.AppImage` + Portable tarball, and `.github/workflows/release.yml`
- **`apps/web` & `packages/*`** — Official Website & ADM Plugin Hub (pnpm Workspace + Cloudflare Workers)
  - **`apps/web`** (`@adm/web`): Full-stack TanStack Start app deployed on Cloudflare Workers (`cloudflare.config.ts`) with D1 (Drizzle ORM + chunked `.zip` archive storage, with optional R2 `PLUGINS_BUCKET` upgrade), GitHub OAuth publishing & moderation workbench, bilingual (`zh-CN` / `en`) docs, OS-aware download center, and machine-readable `/api/v1/registry.json` + `/schemas/plugin/*` endpoints
  - **`packages/plugin-contract`** (`@adm/plugin-contract`): Workers-safe JSON Schema Draft 2020-12 validator (`@cfworker/json-schema`), permission risk analyzer, and `.zip` archive inspector generated from root `/schemas/plugin/*.schema.json`
  - **`packages/db`** (`@adm/db`): Cloudflare D1 Drizzle ORM schema, SQL migrations, seed data, and query layer

## Multi-Language Monorepo Boundaries

| Ecosystem | Root & Members | Toolchain / Lockfile | Native Commands |
| :--- | :--- | :--- | :--- |
| **Rust (Cargo Workspace)** | `Cargo.toml` (`resolver = "3"`, `edition = "2024"`), `crates/*` | `rust-toolchain.toml` (`stable`), `Cargo.lock` | `cargo test --workspace --locked`, `cargo build -p adm-desktop -p adm-daemon -p adm-native-host` |
| **JS/TS (pnpm Workspace)** | `package.json`, `pnpm-workspace.yaml`, `apps/web`, `packages/*` | `.node-version` (`26`), `pnpm@12.29.0`, `pnpm-lock.yaml` | `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, `pnpm run test`, `pnpm run build` |
| **MV3 Extension (Standalone JS)** | `apps/extension/` (zero external runtime deps, intentionally outside pnpm workspace) | Node.js (`.node-version`) | `node apps/extension/build.mjs && node --test 'apps/extension/**/*.test.mjs'` |

### Cross-Language Contract Boundary

- **Single source of truth**: `/schemas/plugin/*.schema.json` (JSON Schema Draft 2020-12). Schema `$id`s are generated from `SITE_ORIGIN` in `packages/plugin-contract/src/site.ts`; run `pnpm run schemas:sync` after changing the domain.
- **Rust consumer**: `crates/adm-plugin` embeds and validates against `/schemas/plugin/`.
- **JS/TS consumer**: `packages/plugin-contract` generates `src/generated/schemas.ts` from `/schemas/plugin/` via `pnpm run schemas:sync` and enforces byte-exact consistency in CI via `pnpm run schemas:check`. `apps/web` serves these schemas publicly at `/schemas/plugin/:name`.

## Quick Start

### 1. Launch the Desktop App (Ironside 0.7)

```bash
# Auto-launches sibling `adm-daemon` if built alongside, or connects to an existing daemon
cargo run -p adm-desktop

# Optional flags:
cargo run -p adm-desktop -- --port 17890
cargo run -p adm-desktop -- --data-dir /path/to/portable-data
```

### 2. Run the Headless Daemon & CLI

```bash
# Start single-instance background daemon (WebSocket :17890 + Local Socket)
cargo run -p adm-daemon -- serve

# Direct multi-connection dynamic work-stealing download
cargo run -p adm-daemon -- download "https://example.com/file.zip" -f "file.zip" -c 8 --dir ./downloads

# Download & losslessly remux HLS (.m3u8) or DASH (.mpd) using pure-Rust remuxer
cargo run -p adm-daemon -- media "https://example.com/master.m3u8" -f "video.mp4" --backend native

# Inspect tasks, queues, and health diagnostics
cargo run -p adm-daemon -- list
cargo run -p adm-daemon -- queue list
cargo run -p adm-daemon -- diagnose
```

### 3. Build & Load the 5-Browser Extension

```bash
# Build dual Chromium (Chrome/Edge/Brave/Opera) and Firefox MV3 packages
node apps/extension/build.mjs
# Outputs:
#   apps/extension/dist/chromium/   -> Load unpacked in Chrome / Edge / Brave / Opera
#   apps/extension/dist/firefox/    -> Load temporary add-on in Firefox (about:debugging)
```

Copy the extension ID shown on the browser's extensions page (`edge://extensions`, `chrome://extensions`) into `--extension-id` below; Chrome, Edge, Brave and Opera will not start the native host without it. After upgrading ADM, click **Reload** for the unpacked extension on that page (or restart the browser) so it loads the rebuilt `apps/extension/dist/chromium` files and the current IPC handshake.

Register the Native Messaging Host manifest for one or all supported browsers:

```bash
cargo run -p adm-daemon -- install-native-host --browser all --extension-id "<YOUR_EXTENSION_ID>"
# Supported --browser values: chrome | edge | brave | opera | firefox | all
```

### 4. Run the Official Website & ADM Plugin Hub (Cloudflare Workers + D1 + R2)

```bash
# Install workspace dependencies
pnpm install --frozen-lockfile

# Apply D1 schema and seed built-in/official plugins locally
pnpm run db:migrate:local

# Optional: configure GitHub OAuth secrets for local publishing
cp apps/web/.dev.vars.example apps/web/.dev.vars

# Start TanStack Start + Cloudflare Workers local dev server (http://localhost:3000)
pnpm run dev
```

Production deployment serves the site at the origin defined once in `packages/plugin-contract/src/site.ts` (`https://adownloadmanager.ironside.rs` today), which also drives the Worker custom domain, `SITE_URL`, the OAuth callback, and the schema `$id`s. The Worker and its bindings are configured solely by `apps/web/cloudflare.config.ts` (the `cf` CLI reads it, so no `wrangler.jsonc` is kept); deploying runs `pnpm --filter @adm/web run deploy` (`vite build` + `cf deploy --prebuilt`), which also provisions the DNS record and TLS certificate for the domain.

Configure GitHub OAuth with `cf workers secrets update GITHUB_CLIENT_ID --worker adownloadmanager` and `cf workers secrets update GITHUB_CLIENT_SECRET --worker adownloadmanager`, and register `<SITE_ORIGIN>/api/auth/github/callback` as the callback URL of the GitHub OAuth app. Remote D1 migrations run via `pnpm --filter @adm/web run db:migrate:remote`, which resolves the D1 database ID from `cloudflare.config.ts` instead of duplicating it.

#### Changing the public domain

Every absolute URL follows `SITE_ORIGIN` in `packages/plugin-contract/src/site.ts`:

1. Edit `SITE_ORIGIN`.
2. Run `pnpm run schemas:sync` (rewrites the schema `$id`s and the generated contract).
3. Add a D1 migration that `replace()`s the old origin in `plugins.homepage` and `plugin_versions.manifest_json` (see `packages/db/migrations/0002_hub_site_origin.sql`), then run `pnpm --filter @adm/web run db:migrate:remote`.
4. Run `pnpm --filter @adm/web run deploy`; the custom domain, `SITE_URL`, OAuth callback, and schema URLs all follow the constant.

## Portable Mode

ADM supports zero-config Portable Mode with no writes to OS user data directories (`%LOCALAPPDATA%\ADM`, `~/Library/Application Support/ADM`, or `~/.local/share/adm`). Resolution precedence (highest to lowest):

1. **CLI flag**: `--data-dir /path/to/data` on both `adm-desktop` and `adm-daemon`
2. **Environment variable**: `ADM_DATA_DIR=/path/to/data`
3. **Flag file**: place an empty `portable.flag` beside `adm-desktop` and `adm-daemon` — runtime files (`adm.db`, `ipc_token`, lock files, local socket, UI preferences, downloads, and WebView cache) are isolated under `<exe_dir>/data/`

## Cross-Platform Packaging

Build release binaries and native installers (see [`packaging/README.md`](./packaging/README.md) for prerequisites and flags):

```bash
# Build all three release binaries
cargo build --release -p adm-desktop -p adm-daemon -p adm-native-host

# Windows (NSIS silent installer + Portable ZIP)
.\packaging\windows\build.ps1

# macOS (ADM.app bundle + DMG disk image)
./packaging/macos/build_dmg.sh

# Linux (.deb + .AppImage + Portable tarball)
./packaging/linux/build_packages.sh
```

## Gates & Releases

One command mirrors every CI gate locally, and one cuts a release:

```bash
# Rust (workspace + zero-JIT mobile matrix + tests), web (lint, fmt, build, typecheck, tests), extension
cargo xtask gate                       # --skip rust,web,extension to narrow it

# Gate -> bump version -> commit + tag vX.Y.Z -> push -> follow release.yml until the GitHub Release is up
cargo xtask release patch              # or minor | major | 0.2.0
cargo xtask release patch --dry-run    # gates + plan only, changes nothing
```

The installers themselves are built by `.github/workflows/release.yml` on native Windows, macOS and Linux runners, triggered by the pushed tag.

## Testing & Verification

```bash
# Run all Rust unit + integration tests across all 8 workspace crates
cargo test --workspace

# Build all 3 primary binaries with zero warnings
cargo build -p adm-desktop -p adm-daemon -p adm-native-host

# Build dual-target browser extensions and run all Node.js extension test suites
node apps/extension/build.mjs && node --test 'apps/extension/**/*.test.mjs'
```

## License

MIT + NO CLAUDE License 1.0 (`MITNC-1.0`) — see [`LICENSE`](./LICENSE).
