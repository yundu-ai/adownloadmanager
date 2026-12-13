# ADM Plugin Manifest, Settings, Permissions & Hook Schemas

Authoritative reference aligned with `schemas/plugin/*.schema.json` (JSON Schema Draft 2020-12) and `crates/adm-plugin/src/`.

## Table of Contents

1. [Manifest Schema (`manifest.schema.json`)](#1-manifest-schema-manifestschemajson)
2. [Multi-Plugin Pipeline Priority & Merge Semantics](#2-multi-plugin-pipeline-priority--merge-semantics)
3. [Dynamic Settings Forms (`settings_schema`)](#3-dynamic-settings-forms-settings_schema)
4. [Sensitive Permissions & Approval State Machine](#4-sensitive-permissions--approval-state-machine)
5. [Lifecycle Hook Request & Response Contracts](#5-lifecycle-hook-request--response-contracts)
6. [JavaScript Sandbox Host API (`adm.*`) & Execution Budgets](#6-javascript-sandbox-host-api-adm--execution-budgets)

---

## 1. Manifest Schema (`manifest.schema.json`)

Every plugin directory must contain `manifest.json` at its root. The manifest schema enforces **`additionalProperties: false`**, so typos or undocumented top-level keys cause immediate validation failure (`PluginStatus::Invalid`).

### Required Top-Level Fields

| Field | Type / Constraint | Notes |
| --- | --- | --- |
| `schema_version` | integer, `const: 1` | Current manifest specification version. |
| `id` | string, len `3..128`, pattern `^[a-z][a-z0-9-]*(\.[a-z0-9][a-z0-9-]*)+$` | Globally unique dot-separated ID (e.g. `builtin.douyin`, `community.bilibili`). Folder name in `<data_dir>/plugins/<id>/` should match `id`. |
| `name` | string, len `1..120` | Human-readable display name shown in ADM Desktop. |
| `version` | string, semver `^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$` | Semantic version (e.g. `1.0.0`, `0.2.0-beta.1`). |
| `runtime` | enum: `"declarative"` \| `"js"` \| `"ts"` \| `"wasm"` | Execution runtime (`ts` is transpiled eagerly on load by pure-Rust `oxc` and runs in `boa_engine`). |
| `capabilities` | unique array, `minItems: 1`, items: `"capture"` \| `"resolve_url"` \| `"download_hooks"` \| `"publish"` \| `"ui"` | Extension points implemented by this plugin. `publish` and `ui` are reserved for future milestones. |

### Conditional & Optional Top-Level Fields

| Field | Type / Constraint | Default / Notes |
| --- | --- | --- |
| `$schema` | string | Optional IDE autocompletion URI (e.g. relative path to `schemas/plugin/manifest.schema.json`). |
| `entry` | string, len `1..256`, pattern `^(?!/)(?!.*\.\.).+$` | **Required when `runtime` is `"js"`, `"ts"`, or `"wasm"`.** Relative path inside the plugin directory (e.g. `"plugin.ts"`, `"plugin.js"`, `"plugin.wasm"`). Omit for `"declarative"`. |
| `description` | string, `maxLength: 1000` | `""` |
| `author` | string, `maxLength: 160` | `""` |
| `homepage` | string, `maxLength: 512` | Optional documentation or source URL. |
| `priority` | integer, `-1000..1000` | `0`. Higher values run earlier in the hook pipeline and **Capture Rule** ordering. |
| `host_patterns` | array of non-empty strings | `[]`. Supports exact domain (`douyin.com`), wildcard subdomain (`*.douyin.com` — matches both `douyin.com` and `www.douyin.com` in `adm-plugin`), or global (`*`). Falls back to `capture.host_patterns` if omitted. |
| `permissions` | object (`#/$defs/permissions`) | Omit entirely for zero-permission plugins. |
| `capture` | object (`#/$defs/capture_rule`) | Declarative browser **Capture Rule**; see `references/capture-rule-guide.md`. |
| `settings_schema` | JSON Schema Draft 2020-12 object | Top-level `"type"` must be `"object"` if specified. Compiled offline by `adm-daemon`. |

### Package Safety Limits (`discovery.rs`)

When importing a folder or `.zip` archive into ADM:
- Symlinks are strictly forbidden anywhere inside the plugin package.
- Path traversal (`..`, absolute paths, Windows drive prefixes) is rejected.
- Maximum **256 files** and **32 MiB** unpacked size.
- Zip archives may place `manifest.json` at root or inside a single top-level wrapper folder.

---

## 2. Multi-Plugin Pipeline Priority & Merge Semantics

Active programmable (`ts` / `js` / `wasm`) plugins matching a request's `host` and required capability are sorted deterministically (`pipeline.rs`):

1. **Source tier** (descending): `UserOverride` (2) > `User` (1) > `Builtin` (0)
2. **`manifest.priority`** (descending)
3. **Host specificity** (descending): exact host (3) > `*.domain.com` (2) > `*` (1)
4. **Plugin `id`** (lexicographical ascending tie-breaker)

How outputs combine across multiple matching plugins:
- **`on_capture_enrich`**: Single-value fields (`filename`, `title`, `category`, `subdirectory`) use **first non-empty winner**. Accumulative fields (`tags`, `metadata` first-key-wins, `preferred_media_urls`, `exclude_media_urls`, `extra_media`, `extra_subtitles`) merge in priority order.
- **`on_resolve_url`**: **First valid non-null resolution wins** and terminates the chain.
- **`before_download`**: Single-value overrides (`filename`, `category`, `subdirectory`) use first non-empty winner; `headers_patch` and `remove_headers` **chain sequentially** so later plugins see updated headers and filename.
- **`after_download`**: Runs asynchronously for every matching plugin; errors are recorded as diagnostics and never fail a completed **Download Task**.

---

## 3. Dynamic Settings Forms (`settings_schema`)

`adm-daemon` validates `settings_schema` offline under Draft 2020-12, merges `properties.<key>.default` values automatically before passing settings to hooks, and validates user edits before saving to SQLite. **ADM Desktop (`Settings -> Plugins`)** renders native controls directly from `properties`:

| JSON Schema Property Shape | Rendered ADM Desktop Control | Useful Keywords |
| --- | --- | --- |
| `"type": "boolean"` | Native toggle switch | `title`, `description`, `default` |
| `"type": "string"` + `"enum": [...]` | Dropdown select | `title`, `description`, `default`, `enum` |
| `"type": "string"` | Text / template input | `title`, `description`, `default`, `minLength`, `maxLength`, `pattern` |
| `"type": "integer"` or `"number"` | Numeric / stepper input | `title`, `description`, `default`, `minimum`, `maximum` |

Best practices:
- Always set `"$schema": "https://json-schema.org/draft/2020-12/schema"`, `"type": "object"`, and `"additionalProperties": false`.
- Provide a valid `"default"` on every property so fresh installs pass `validate_settings_value` with zero user action.
- Keep property names `snake_case`, and provide concise `title` + `description` strings.

```json
"settings_schema": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "type": "object",
  "additionalProperties": false,
  "properties": {
    "filename_template": {
      "type": "string",
      "title": "Filename Template",
      "description": "Placeholders: {author}, {title}, {id}.",
      "default": "{author} - {title}",
      "minLength": 1,
      "maxLength": 120
    },
    "quality_preference": {
      "type": "string",
      "title": "Preferred Quality",
      "enum": ["best", "1080p", "720p"],
      "default": "best"
    },
    "strip_hashtags": {
      "type": "boolean",
      "title": "Strip #hashtags",
      "default": false
    },
    "max_filename_length": {
      "type": "integer",
      "title": "Max Filename Length",
      "default": 120,
      "minimum": 24,
      "maximum": 200
    }
  }
}
```

---

## 4. Sensitive Permissions & Approval State Machine

All `permissions` sub-objects enforce `additionalProperties: false`:

```json
"permissions": {
  "network": {
    "domains": ["api.example.com", "*.cdn.example.com"]
  },
  "fs": {
    "plugin_data": true,
    "download_artifacts": false
  },
  "process": {
    "programs": ["ffmpeg"]
  },
  "publish": {
    "platforms": ["example_platform"]
  }
}
```

### Runtime Guardrails (`permissions.rs` & `host.rs`)

- **`network.domains`**: Only `http://` and `https://` URLs matching an approved domain pattern are permitted. Redirects (up to 5 hops) re-validate every target host against the same allowlist (prevents SSRF redirect bypass). Timeout is clamped to `100..15000 ms` (default `5000 ms`); response body is capped at **2 MiB**.
- **`fs`**:
  - `plugin_data: true`: Grants read/write inside `<data_dir>/plugin_data/<plugin-id>/` (relative paths resolve here).
  - `download_artifacts: true`: Grants access to the completed task's output parent directory during `after_download`.
  - Parent traversal (`..`), other plugins' `plugin_data/*`, and ADM protected files (`publish/`, `ipc_token`, `*.db`, `*.sqlite`) are always blocked. Read/write size is capped at **2 MiB** UTF-8 text.
- **`process.programs`**: Allowlisted executable names only (`^[A-Za-z0-9._-]+$`, no `/` or `\`), executed directly without shell expansion, working directory set to `plugin_data_dir`, 10 s timeout.
- **`publish.platforms`**: Reserved for future third-party **Publish Adapter** support.

### Activation State Machine

```text
Discovered
  ├── invalid manifest / missing entry / invalid wasm ──▶ Invalid (diagnostic shown)
  ├── built-in OR zero sensitive permissions          ──▶ Active (auto-enabled)
  └── third-party WITH sensitive permissions          ──▶ PendingApproval
        └── user approves current permission hash     ──▶ Active
Active
  ├── user disables                                   ──▶ Disabled
  └── plugin upgrade adds NEW unapproved permission   ──▶ PendingApproval
```

---

## 5. Lifecycle Hook Request & Response Contracts

All 8 hook schemas enforce **`additionalProperties: false`**. Returning an unknown key causes `adm-daemon` to reject the plugin's output and log a schema diagnostic. Returning `null` (JS) or `Ok(None)` (Wasm) cleanly abstains.

### 5.1 `on_capture_enrich` (requires capability `"capture"`)

- **Request** (`capture_enrich.request.schema.json`):
  - Required: `page_url` (string), `host` (string)
  - Optional: `page_title` (string \| null), `fields` (map of `string -> string | null`), `raw_snapshots` (object), `media` (array of `{ url, kind?, mime?, label?, filename?, drm_protected? }`), `subtitles` (array of `{ url, language?, label?, format? }`)
- **Response** (`capture_enrich.response.schema.json`, all optional):
  - `filename` (string \| null, max 240)
  - `title` (string \| null, max 240)
  - `category` (string \| null, max 120)
  - `subdirectory` (string \| null, max 160)
  - `tags` (array of strings, max 32 items, each max 80 chars)
  - `metadata` (object mapping key -> string, each value max 512 chars)
  - `preferred_media_urls` (array of non-empty strings)
  - `exclude_media_urls` (array of non-empty strings)
  - `extra_media` (array of `{ url, kind?, mime?, label?, filename? }`, `additionalProperties: false` — note: cannot unset DRM)
  - `extra_subtitles` (array of `{ url, language?, label?, format? }`, `additionalProperties: false`)

### 5.2 `on_resolve_url` (requires capability `"resolve_url"`)

- **Request** (`resolve_url.request.schema.json`):
  - Required: `url` (string), `host` (string)
  - Optional: `headers` (`map<string, string>`)
- **Response** (`resolve_url.response.schema.json`):
  - **Required**: `download_url` (non-empty string)
  - Optional: `filename` (string \| null, max 240), `headers` (`map<string, string>`), `category` (string \| null, max 120), `subdirectory` (string \| null, max 160), `metadata` (`map<string, string>`, values max 512)

### 5.3 `before_download` (requires capability `"download_hooks"`)

- **Request** (`before_download.request.schema.json`):
  - Required: `task_id` (string), `url` (string), `host` (string), `filename` (string)
  - Optional: `category` (string \| null), `headers` (`map<string, string>`)
- **Response** (`before_download.response.schema.json`, all optional):
  - `filename` (string \| null, max 240)
  - `headers_patch` (`map<string, string>`)
  - `remove_headers` (array of header names to delete, case-insensitive)
  - `category` (string \| null, max 120)
  - `subdirectory` (string \| null, max 160)

### 5.4 `after_download` (requires capability `"download_hooks"`)

- **Request** (`after_download.request.schema.json`):
  - Required: `task_id` (string), `url` (string), `host` (string), `filename` (string), `output_path` (string)
  - Optional: `category` (string \| null), `total_bytes` (integer >= 0 \| null)
- **Response** (`after_download.response.schema.json`, all optional):
  - `notes` (string \| null, max 512)
  - `artifacts_created` (array of non-empty path strings)

---

## 6. TypeScript / JavaScript Sandbox Host API (`adm.*`) & Execution Budgets

In `ts` (`oxc` -> `boa_engine`) and `js` (`boa_engine`) plugins, define top-level hook functions (`export function on_capture_enrich(req: CaptureEnrichRequest) { ... }` or `function on_capture_enrich(req) { ... }`; `const`/`let` arrow functions are also supported). Single-file `ts` plugins support `import type` (refer to `schemas/plugin/adm-plugin.d.ts`) and reject cross-file runtime `import`s at load time. Every invocation runs in a fresh isolated `Context` with a read-only global `adm` object:

| Method | Signature | Permission Required |
| --- | --- | --- |
| `adm.getSettings()` | `() -> object` (merged with `settings_schema` defaults) | None |
| `adm.log(level, message)` | `(level: "debug"\|"info"\|"warn"\|"error", msg: string) -> void` | None |
| `adm.httpRequest(req)` | `({ method, url, headers?, body?, timeout_ms? }) -> { status, final_url, headers, body }` | `permissions.network.domains` |
| `adm.fsReadText(path)` | `(path: string) -> string` | `permissions.fs` |
| `adm.fsWriteText(path, content)` | `(path: string, content: string) -> void` | `permissions.fs` |
| `adm.runProcess(program, args)` | `(program: string, args: string[]) -> { exit_code, stdout, stderr }` | `permissions.process.programs` |

### Hook Resource Limits (`runtime/mod.rs` & `runtime/js.rs`)

| Hook | Wall-Clock Timeout | JS Loop Limit | JS Recursion Limit | Wasm Fuel Budget |
| --- | --- | --- | --- | --- |
| `on_capture_enrich` | `500 ms` | `100,000` | `128` | `10,000,000` |
| `before_download` | `1,500 ms` | `250,000` | `128` | `25,000,000` |
| `on_resolve_url` | `10,000 ms` | `1,000,000` | `128` | `100,000,000` |
| `after_download` | `15,000 ms` | `1,000,000` | `128` | `100,000,000` |
