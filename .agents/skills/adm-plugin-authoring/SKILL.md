---
name: adm-plugin-authoring
description: Author, modify, debug, and validate ADM (A Download Manager) plugins for any website (Douyin/抖音, Bilibili/B站, YouTube, Xiaohongshu/小红书, or niche media sites) across declarative Capture Rules, sandboxed JavaScript (boa_engine), and WebAssembly Component Model (WIT / wasmtime) runtimes. Use this skill whenever the user asks to create a site plugin, write or migrate a Capture Rule or Site Rule, customize video filename enrichment, resolve page URLs, patch download headers, add post-download hooks, define a Draft 2020-12 settings_schema form, scaffold a JS or Rust-WIT plugin, or validate an ADM plugin package — even if they do not explicitly mention adm-plugin-authoring.
license: MIT
compatibility: Designed for ADM (A Download Manager) plugin authoring. Bundled scripts require Python 3.9+ (optional jsonschema package enables full Draft 2020-12 meta-validation alongside the built-in stdlib validator); Rust with the wasm32-wasip2 target and wit-bindgen is only needed when compiling Wasm Component plugins.
---

# ADM Plugin Authoring

Build valid, least-privilege, drop-in plugins for **ADM (A Download Manager)**. ADM uses a **hybrid dual-side architecture** (ADR-0012):
- **Browser Extension (MV3)**: Executes only pure declarative JSON **Capture Rules** (zero `eval`, zero dynamic script injection) to collect page metadata, active-media fields, **Media Stream** URLs, and **Subtitle Track** hints.
- **`adm-daemon` Sandbox**: Runs optional programmable lifecycle hooks in isolated **JavaScript (`boa_engine`)** or **WebAssembly Component Model (`wasmtime` WIT `adm:plugin@0.1.0`)** runtimes, governed by JSON Schema Draft 2020-12 contracts and capability-gated permissions.

## 1. Choose the Right Runtime

Pick the simplest runtime that satisfies the site's needs:

| Need | Runtime | Entry | When to choose |
| --- | --- | --- | --- |
| CSS title selector, JSON/regex media or subtitle sniffing, or migrating a legacy **Site Rule** | `declarative` | _(none)_ | Zero code required; runs purely as a browser **Capture Rule** with zero sandbox overhead. |
| Smart filename cleaning/templates, SPA fallback naming, stream filtering/reordering, URL resolution, header patching, or post-download scripts | `js` | `plugin.js` | **Default choice for ~90% of plugins.** Zero build toolchain; runs in `boa_engine`. See `plugins/builtin/douyin/` for the canonical reference. |
| Compute-heavy parsing, binary protocol/non-DRM decoding, or static-language tooling (Rust, Go, etc.) | `wasm` | `plugin.wasm` | Compiles against `wit/adm-plugin/world.wit` (`adm:plugin@0.1.0`); runs in `wasmtime` with identical hooks, permissions, and fuel/timeout guards. |

## 2. Step-by-Step Authoring Workflow

Follow this end-to-end loop so every plugin package loads cleanly on the first reload:

### Step 1: Scaffold the Plugin Package

Run the bundled scaffolder instead of hand-writing boilerplate:

```bash
python3 .agents/skills/adm-plugin-authoring/scripts/init_plugin.py \
  --id community.my-site \
  --name "My Site Smart Naming" \
  --runtime js \
  --hosts "example.com,*.example.com" \
  --capabilities capture \
  --out ./out-plugins
```

- `--id` must be dot-separated lowercase kebab-case matching `^[a-z][a-z0-9-]*(\.[a-z0-9][a-z0-9-]*)+$` (e.g. `community.bilibili`, `community.xiaohongshu`).
- `--runtime` accepts `declarative`, `js`, or `wasm`.
- `--capabilities` accepts a comma-separated subset of `capture`, `resolve_url`, `download_hooks`, `publish`, `ui` (note: `publish` and `ui` are reserved for future milestones).

### Step 2: Configure `manifest.json`, Capture Rule, and `settings_schema`

1. Set top-level `host_patterns` (exact host, `*.domain.com`, or `*`) and `priority` (`-1000..1000`, higher runs earlier).
2. Add a declarative `capture` block whenever the plugin needs browser-side context from live DOM, SPA active cards/modals, main-world globals, or network JSON responses.
   - Read [`references/capture-rule-guide.md`](references/capture-rule-guide.md) for `active_media_scope`, the 6 field source kinds (`dom`, `global`, `response_json`, `url_param`, `url_regex`, `meta`), SPA multi-card handling, and the annotated `builtin.douyin` walkthrough.
3. Expose user-configurable options via Draft 2020-12 `settings_schema` (top-level `"type": "object"`). ADM Desktop automatically renders native toggles, text/template inputs, numeric steppers, and enum dropdowns in **Settings -> Plugins** with zero UI code.
   - Read [`references/manifest-and-schemas.md`](references/manifest-and-schemas.md) for every manifest constraint, `settings_schema` form control, permission block, and all 4 Hook schemas.

### Step 3: Implement Lifecycle Hooks (`js` or `wasm`)

Only implement hooks matching your declared `capabilities`. Return `null` (JS) or `Ok(None)` (Wasm) to abstain and pass control to lower-priority plugins in the pipeline.

- **`capture` -> `on_capture_enrich(req)`** (budget: 500 ms): Clean and format `filename`/`title`, suggest `category`/`subdirectory`, attach `tags`/`metadata`, reorder/filter media (`preferred_media_urls`, `exclude_media_urls`), or append `extra_media`/`extra_subtitles`. Keep this hook pure and fast — avoid network calls during capture enrichment.
- **`resolve_url` -> `on_resolve_url(req)`** (budget: 10 s): Resolve a pasted page URL into a direct `download_url`, optional `filename`, `headers`, `category`, `subdirectory`, and `metadata`. First non-null winner terminates the chain.
- **`download_hooks` -> `before_download(req)`** (budget: 1.5 s): Patch/remove request headers (`headers_patch`, `remove_headers`), refine `filename`, or set `category`/`subdirectory` right before transfer starts.
- **`download_hooks` -> `after_download(req)`** (budget: 15 s): Run async post-processing after completion (e.g. write sidecar metadata, invoke an allowlisted tool). Errors are isolated as diagnostics and never fail a completed **Download Task**.

Host bridge methods:
- **JS (`adm.*`)**: `adm.getSettings()`, `adm.log(level, msg)`, `adm.httpRequest(req)`, `adm.fsReadText(path)`, `adm.fsWriteText(path, content)`, `adm.runProcess(program, args)`.
- **Wasm (`adm:plugin/host@0.1.0`)**: Read [`references/wit-component-guide.md`](references/wit-component-guide.md) for the exact WIT contract, `wit-bindgen` macros, and `wasm32-wasip2` build steps.

### Step 4: Validate Offline Before Installing

For `wasm` plugins, compile the component first:

```bash
rustup target add wasm32-wasip2
cargo build --target wasm32-wasip2 --release
cp target/wasm32-wasip2/release/<crate_lib_name>.wasm plugin.wasm
```

Always run the offline package validator (uses repo `schemas/plugin/manifest.schema.json` with Draft 2020-12 `jsonschema` when installed plus a full stdlib fallback):

```bash
python3 .agents/skills/adm-plugin-authoring/scripts/validate_plugin.py <path/to/plugin-dir>
```

Pass `--strict` to require a built `plugin.wasm` binary even inside a Rust source directory. Fix every reported path error until exit code is `0`.

### Step 5: Install, Override, and Hot-Reload in ADM

Install the validated plugin folder into `<data_dir>/plugins/<plugin-id>/` (or import the folder / `.zip` via **ADM Desktop -> Settings -> Plugins -> Import**):

- **Windows**: `%LOCALAPPDATA%\ADM\plugins\<plugin-id>\`
- **macOS**: `~/Library/Application Support/ADM/plugins/<plugin-id>/`
- **Linux**: `${XDG_DATA_HOME:-~/.local/share}/adm/plugins/<plugin-id>/`
- **Portable Mode**: `<portable_data_dir>/plugins/<plugin-id>/` (resolved via `--data-dir`, `ADM_DATA_DIR`, or sibling `portable.flag` -> `./data`)

Click **Reload Plugins** in ADM Desktop to hot-load the plugin and push updated **Capture Rules** to all connected browsers without restarting. Placing a folder with the same ID as a built-in plugin (such as `builtin.douyin`) creates a reversible `UserOverride`; removing that folder restores the built-in version.

## 3. Security, Compliance, and Sandbox Guardrails

These rules exist to keep ADM safe for everyday users and compliant with browser extension stores:

1. **Least-privilege permissions**: Omit `permissions` entirely when the plugin only transforms browser-captured fields. Zero-permission plugins activate automatically (`Active`). Any third-party plugin declaring `network`, `fs`, `process`, or `publish` enters `PendingApproval` until the user explicitly approves it in ADM Desktop — and adding a new permission later re-triggers approval.
2. **Zero DRM circumvention (ADR-0006)**: Never decrypt, strip keys from, or bypass Widevine, FairPlay, or PlayReady streams, and never try to mask `drm_protected` media. Keep DRM streams disabled while preserving public **Subtitle Track** downloads.
3. **MV3 CSP boundary (ADR-0012)**: Browser-side `capture` rules must remain purely declarative JSON — no script strings, no `eval`, no DOM mutation.
4. **Sanitize filenames defensively**: Always strip OS-forbidden characters (`<>:"/\|?*` and control bytes), collapse whitespace/newlines, trim trailing dots/spaces, and cap length so filenames work across Windows, macOS, and Linux.
5. **Respect package & sandbox limits**: Keep packages free of symlinks and `..` path traversal, `<= 256` files, and `<= 32 MiB` unpacked (never ship Rust `target/` inside a distributed `.zip`). Never rely on ambient WASI FS/net or attempt to read ADM's SQLite DB, `ipc_token`, `publish/`, or sibling `plugin_data/` directories (strictly blocked by `PermissionGuard`).

## 4. Bundled Resources

Read only the references needed for your current task:

- [`references/manifest-and-schemas.md`](references/manifest-and-schemas.md) — Complete Draft 2020-12 `manifest.schema.json` reference, pipeline priority/merge rules, `settings_schema` Desktop form mapping, permission scopes, JS `adm.*` host API, and all 4 Hook request/response schemas.
- [`references/capture-rule-guide.md`](references/capture-rule-guide.md) — Declarative **Capture Rule** authoring, `active_media_scope` for SPA feeds/modals, all 6 `fields` source kinds, annotated `plugins/builtin/douyin/` walkthrough, and multi-site patterns.
- [`references/wit-component-guide.md`](references/wit-component-guide.md) — Canonical `wit/adm-plugin/world.wit` (`adm:plugin@0.1.0`) contract, Rust `wit-bindgen` + `wasm32-wasip2` build steps, fuel/epoch budgets, and capability-gated host imports.
- `scripts/init_plugin.py` — Zero-dependency Python 3 CLI to scaffold `declarative`, `js`, or `wasm` plugin directories.
- `scripts/validate_plugin.py` — Offline Draft 2020-12 + stdlib fallback validator for plugin manifests, `settings_schema`, and entry artifacts.
- `assets/templates/` — Ready-to-edit starter packages: `declarative/`, `js/`, and `wasm-rust/`.
