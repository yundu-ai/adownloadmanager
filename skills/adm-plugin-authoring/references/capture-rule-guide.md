# ADM Declarative Capture Rule Authoring Guide

Authoritative reference for writing browser-side **Capture Rules** (`manifest.json -> "capture"`) under Manifest V3 CSP constraints, plus an annotated walkthrough of the official `builtin.douyin` plugin.

## Table of Contents

1. [Why Declarative Capture Rules](#1-why-declarative-capture-rules)
2. [Capture Rule Schema Overview](#2-capture-rule-schema-overview)
3. [Handling Modern SPAs with `active_media_scope`](#3-handling-modern-spas-with-active_media_scope)
4. [Multi-Source Field Collection (`fields`)](#4-multi-source-field-collection-fields)
5. [Media & Subtitle Sniffing Fields (Legacy Site Rule Compatible)](#5-media--subtitle-sniffing-fields-legacy-site-rule-compatible)
6. [Annotated Walkthrough: `plugins/builtin/douyin/`](#6-annotated-walkthrough-pluginsbuiltindouyin)
7. [Design Patterns for Common Websites](#7-design-patterns-for-common-websites)

---

## 1. Why Declarative Capture Rules

Chromium and Firefox Manifest V3 prohibit `eval`, `new Function`, and remote script injection. ADM bridges live browser state and programmable logic cleanly:

1. `adm-daemon` compiles all active plugins' `capture` blocks (plus legacy **Site Rules** at priority `-500`) and hot-pushes them to connected browser extensions over IPC.
2. The browser extension executes each **Capture Rule** purely declaratively to extract named `fields` (e.g. `author`, `description`, `video_id`), **Media Stream** URLs, and **Subtitle Track** hints.
3. For `ts`, `js`, or `wasm` plugins declaring `"capture"` in `capabilities`, the extension sends the structured snapshot (`page_url`, `host`, `page_title`, `fields`, `media`, `subtitles`) to `adm-daemon`'s `on_capture_enrich` pipeline and fills the returned filename, title, tags, and filtered/reordered candidates directly into the Shadow DOM media panel, Popup, and **Download Offer** confirmation dialog.

If `adm-daemon` is unreachable or a hook times out, the extension falls back gracefully to default page title naming.

---

## 2. Capture Rule Schema Overview

All keys inside `"capture"` obey `additionalProperties: false` (`manifest.schema.json -> #/$defs/capture_rule`):

| Field | Type | Default | Purpose |
| --- | --- | --- | --- |
| `host_patterns` | `string[]` | `[]` (inherits top-level `manifest.host_patterns`) | Domain match list (`example.com`, `*.example.com`, `*`). At least one of top-level or `capture.host_patterns` must be non-empty for the rule to compile. |
| `title_selector` | `string \| null` | `null` | Simple CSS selector for fallback page title extraction (legacy **Site Rule** compatible). |
| `active_media_scope` | object | omitted | Locates the DOM container of the currently playing video in multi-card SPA feeds and modal overlays. |
| `fields` | `Record<string, FieldSource[]>` | `{}` | Named field extraction map. Each field defines an ordered fallback chain of sources. |
| `response_url_patterns` | `string[]` | `[]` | Substring or regex patterns matching intercepted JSON API response URLs for media extraction. |
| `media_json_paths` | `string[]` | `[]` | Dot-paths (supporting `*` wildcard segments) extracting `http(s)://` media URLs from matched JSON responses. |
| `media_regexes` | `string[]` | `[]` | Regexes extracting `http(s)://` media URLs (group 1 or full match) from matched responses. |
| `subtitle_url_patterns` | `string[]` | `[]` | URL patterns identifying **Subtitle Track** endpoints. |
| `subtitle_json_paths` | `string[]` | `[]` | Dot-paths extracting subtitle URLs from matched JSON responses. |
| `subtitle_regexes` | `string[]` | `[]` | Regexes extracting subtitle URLs from matched responses. |
| `subtitle_protocol` | `"generic"` \| `"youtube_timedtext"` \| `"bilibili_bcc"` | `"generic"` | Protocol hint for specialized subtitle parsers. |

---

## 3. Handling Modern SPAs with `active_media_scope`

On single-page apps (Douyin feeds, TikTok/Reels, YouTube Shorts, Xiaohongshu modals, Bilibili feeds), the DOM simultaneously holds preloaded previous, current, and next video cards. A naive `document.querySelector(".author")` often grabs the wrong card.

Configure `active_media_scope` to anchor DOM queries to the active video:

```json
"active_media_scope": {
  "container_selectors": [
    "[data-e2e='feed-active-video']",
    ".swiper-slide-active",
    "[data-e2e='video-detail']"
  ],
  "modal_selectors": [
    "[data-e2e='video-modal']",
    "[role='dialog']"
  ],
  "prefer_playing_video": true
}
```

- **`container_selectors`**: Ordered CSS selectors checked as ancestors (or active card markers) around the active `<video>` element. Put the most specific active-card selector first.
- **`modal_selectors`**: Selectors identifying an open popup/overlay player (such as `?modal_id=...` dialogs on profile pages).
- **`prefer_playing_video`** (default `true`): Prefers a `<video>` that is currently playing (or has the largest visible viewport intersection) when choosing which card is active.

---

## 4. Multi-Source Field Collection (`fields`)

Each entry in `capture.fields` maps a field name (consumed as `req.fields.<name>` inside `on_capture_enrich`) to an **ordered array of fallback `field_source` objects**. The extension tries each source in order and uses the first non-empty string value.

Every `field_source` requires `"kind"` and enforces `additionalProperties: false`:

### 4.1 `dom` — Scoped CSS Selector Extraction

```json
{
  "kind": "dom",
  "scope": "active_media",
  "selectors": ["[data-e2e='feed-video-nickname']", ".account-name"],
  "attribute": "data-nickname"
}
```

- `scope`: `"active_media"` (default) | `"modal"` | `"document"`. Best practice: try `active_media` first, then `modal`, then `document` as fallback.
- `selectors`: Ordered CSS selectors tried within the chosen scope.
- `attribute` (optional): Read an HTML attribute instead of element text content (omit to read normalized `textContent`).

### 4.2 `global` — Read-Only Main-World Global Object Path

```json
{
  "kind": "global",
  "path": "RENDER_DATA",
  "url_decode": true,
  "parse_json": true
}
```

- `path`: Dot-separated property path read safely from the page's main world (e.g. `RENDER_DATA`, `__INITIAL_STATE__.videoData.title`, `ytInitialPlayerResponse.videoDetails.author`).
- `url_decode` (boolean, default `false`): Applies `decodeURIComponent` before parsing (useful for URL-encoded SSR hydration payloads like Douyin `RENDER_DATA`).
- `parse_json` (boolean, default `false`): Parses a JSON string into an object/value when stored serialized in a global or hydration container.

### 4.3 `response_json` — Non-Destructive Network Response JSON Extraction

```json
{
  "kind": "response_json",
  "url_patterns": ["/aweme/v1/web/aweme/detail", "/aweme/v1/web/tab/feed"],
  "json_path": "aweme_detail.author.nickname",
  "match_key_path": "aweme_detail.aweme_id"
}
```

- `url_patterns`: URL substrings or regexes matching intercepted XHR/fetch responses.
- `json_path`: Dot-path into the parsed JSON body (supports `*` wildcard over arrays/objects).
- `match_key_path` (optional): Dot-path to an ID field (e.g. `aweme_id`, `bvid`) used to correlate feed list items with the currently active video rather than grabbing an unrelated entry.

### 4.4 `url_param` — Page URL Query Parameter

```json
{
  "kind": "url_param",
  "param": "modal_id"
}
```

- Extracts `new URL(page_url).searchParams.get(param)` (e.g. `modal_id`, `v`, `p`).

### 4.5 `url_regex` — Page URL Regular Expression

```json
{
  "kind": "url_regex",
  "regex": "/(?:video|note)/(\\d+)",
  "group": 1
}
```

- `regex`: Regular expression executed against `page_url`. Remember JSON escaping (`\\d`, `\\/`).
- `group`: Capture group index (`>= 0`, default `1`).

### 4.6 `meta` — Document `<meta>` Tag Extraction

```json
{
  "kind": "meta",
  "selectors": ["meta[name='description']", "meta[property='og:description']"],
  "attribute": "content"
}
```

- Ideal as the final fallback when SPA selectors change after a site redesign.

---

## 5. Media & Subtitle Sniffing Fields (Legacy Site Rule Compatible)

For sites where video or subtitle URLs live inside JSON API payloads instead of standard `.m3u8`/`.mpd` requests, use the declarative extraction fields:

```json
"capture": {
  "host_patterns": ["video.example.com"],
  "response_url_patterns": ["/api/v2/playinfo"],
  "media_json_paths": ["data.streams.*.play_url", "data.hls_manifest"],
  "media_regexes": ["\"playUrl\"\\s*:\\s*\"(https://[^\"]+\\.m3u8[^\"]*)\""],
  "subtitle_url_patterns": ["/api/v2/subtitles"],
  "subtitle_json_paths": ["data.subtitles.*.url"],
  "subtitle_protocol": "generic"
}
```

- `media_json_paths` resolves `*` across arrays and object values, collecting strings starting with `http://` or `https://`.
- **DRM boundary (ADR-0006)**: ADM automatically inspects manifests for Widevine, FairPlay, PlayReady, `SAMPLE-AES`, and `<ContentProtection>`. Never attempt to hide or strip DRM markers; public **Subtitle Track** downloads remain independently accessible on DRM pages.

---

## 6. Annotated Walkthrough: `plugins/builtin/douyin/`

Inspect `plugins/builtin/douyin/manifest.json` and `plugins/builtin/douyin/plugin.ts` as the gold-standard ADM plugin:

1. **Zero sensitive permissions**: No `permissions` block is declared, so it runs purely on browser-collected context and activates immediately (`PluginStatus::Active`).
2. **Multi-context `active_media_scope`**: Covers recommendation feeds (`[data-e2e='feed-active-video']`, `.swiper-slide-active`), detail pages (`[data-e2e='video-detail']`), and profile modal players (`[data-e2e='video-modal']`, `[role='dialog']`) with `prefer_playing_video: true`.
3. **Resilient 3-field fallback chains**:
   - `author`: `dom(active_media)` -> `dom(modal)` -> `dom(document)` -> `response_json` (`/aweme/v1/web/...` matched by `aweme_id`) -> `global(RENDER_DATA, url_decode+parse_json)`.
   - `description`: `dom(active_media)` -> `dom(modal)` -> `dom(document)` -> `response_json` -> `meta(description / og:description)`.
   - `video_id`: `url_param(modal_id)` -> `url_regex(/(?:video|note)/(\d+))` -> `dom(active_media, data-e2e-vid)` -> `response_json`.
4. **Configurable Draft 2020-12 `settings_schema`**: Exposes `filename_template`, `strip_hashtags`, `strip_at_prefix`, `append_video_id`, and `max_filename_length` (`24..200`, default `120`).
5. **Deterministic cleaning & fallback chain in `plugin.ts`**:
   - Reads `adm.getSettings()` with safe fallbacks and clamps `max_filename_length`.
   - Strips leading `@`/`＠` from author, optionally removes `#topic` hashtags, strips noisy site suffixes (`- 抖音`, `抖音-记录美好生活`), removes cross-OS illegal filename chars (`<>:"/\|?*` + control chars), and truncates by Unicode code points (`Array.from`) so CJK/emoji characters are never split mid-surrogate.
   - Fallback order:
     1. `author` + `description` -> apply `filename_template` (`{author} - {description}`)
     2. `author` + `video_id` -> `{author} - {video_id}`
     3. `description` only -> `{description}`
     4. `author` only -> `{author}`
     5. Cleaned `page_title` -> fallback stem
     6. Nothing usable -> return `null` so ADM falls back to its built-in default naming.
   - Returns strictly schema-compliant `{ filename, title, tags, metadata }`.

---

## 7. Design Patterns for Common Websites

| Site Archetype | Recommended `fields` Strategy | Tips |
| --- | --- | --- |
| **Short-video SPA feeds** (Douyin, TikTok, Shorts, Reels) | Always configure `active_media_scope` + `dom(active_media)` -> `dom(modal)` -> `response_json(match_key_path)` + `url_regex`/`url_param` for ID. | Prefer `data-*` semantic attributes over hashed CSS utility classes. |
| **Long-form video pages** (Bilibili, YouTube, Vimeo) | Combine `url_regex` / `url_param` (`BV[0-9A-Za-z]+`, `v`) with `global` SSR state (`__INITIAL_STATE__`, `ytInitialPlayerResponse`), `dom(document)`, and `meta(og:title)`. | Include part/episode numbers (`p` query param) in `fields` when multi-part videos exist; set `subtitle_protocol` (`bilibili_bcc` / `youtube_timedtext`) if extracting native subtitles. |
| **Image/note + video platforms** (Xiaohongshu, Weibo) | Include modal selectors (`[role='dialog']`) for feed detail overlays + `dom` author/title + `meta(og:title)` fallback. | Strip trailing platform brand suffixes in `on_capture_enrich` and deduplicate hashtags. |
| **Direct API / niche media portals** | Start with `"runtime": "declarative"` + `response_url_patterns` + `media_json_paths`; upgrade to `"ts"` (or `"js"`) only when you need custom naming, stream preference, or header patching. | Keep `on_capture_enrich` free of network calls; use `on_resolve_url` + minimal `permissions.network.domains` only for pasted URLs. |
