import { MANIFEST_SCHEMA_URL } from "@adm/plugin-contract"

import type { Locale } from "../i18n/context"

export interface DocSection {
  heading: string
  paragraphs: string[]
  code?: {
    language: string
    content: string
  }
}

export interface DocPage {
  slug: string
  title: Record<Locale, string>
  summary: Record<Locale, string>
  sections: Record<Locale, DocSection[]>
}

export const DOC_PAGES: DocPage[] = [
  {
    slug: "quick-start",
    title: {
      "zh-CN": "快速上手",
      en: "Quick Start",
    },
    summary: {
      "zh-CN": "了解 ADM 的双进程架构（adm-desktop + adm-daemon）以及 CLI / 桌面端启动方式。",
      en: "Understand ADM's dual-process architecture (adm-desktop + adm-daemon) and launch desktop or CLI mode.",
    },
    sections: {
      "zh-CN": [
        {
          heading: "架构概览",
          paragraphs: [
            "ADM 由单实例后台守护进程 adm-daemon（承载动态多段下载引擎、队列调度器、站点抓取器、SQLite WAL 存储与插件沙箱）和纯 Rust Dioxus 0.7 桌面端 adm-desktop 构成。",
            "桌面端与浏览器扩展通过本地 WebSocket（ws://127.0.0.1:17890，带 Bearer Token 与 Origin 校验）及 Native Messaging 本地套接字双通道通信。",
          ],
        },
        {
          heading: "启动桌面端或无头 CLI",
          paragraphs: [
            "直接运行 adm-desktop 会自动拉起同级目录下的 adm-daemon；服务器或脚本场景也可独立使用 CLI 子命令。",
          ],
          code: {
            language: "bash",
            content: `# 启动桌面客户端（自动拉起或复用 adm-daemon）
cargo run -p adm-desktop

# 无头多段动态工作窃取下载
cargo run -p adm-daemon -- download "https://example.com/file.zip" -f "file.zip" -c 8

# 纯 Rust 无损下载并封装 HLS / DASH 媒体流
cargo run -p adm-daemon -- media "https://example.com/master.m3u8" -f "video.mp4" --backend native`,
          },
        },
      ],
      en: [
        {
          heading: "Architecture Overview",
          paragraphs: [
            "ADM separates a single-instance background daemon (adm-daemon) owning the dynamic work-stealing engine, scheduler, SQLite WAL store, and plugin sandboxes from the pure-Rust Dioxus 0.7 desktop UI (adm-desktop).",
            "Both the desktop UI and the 5-browser MV3 extension communicate over authenticated local WebSocket (ws://127.0.0.1:17890) with Native Messaging local socket fallback.",
          ],
        },
        {
          heading: "Launch Desktop or Headless CLI",
          paragraphs: [
            "Running adm-desktop automatically spawns a sibling adm-daemon when needed, or you can drive downloads directly via CLI.",
          ],
          code: {
            language: "bash",
            content: `# Launch Desktop App (auto-starts sibling adm-daemon)
cargo run -p adm-desktop

# Direct multi-segment work-stealing download
cargo run -p adm-daemon -- download "https://example.com/file.zip" -f "file.zip" -c 8

# Pure-Rust lossless HLS / DASH remux to MP4
cargo run -p adm-daemon -- media "https://example.com/master.m3u8" -f "video.mp4" --backend native`,
          },
        },
      ],
    },
  },
  {
    slug: "portable-mode",
    title: {
      "zh-CN": "便携模式（Portable Mode）",
      en: "Portable Mode",
    },
    summary: {
      "zh-CN": "零配置隔离所有运行数据、SQLite 数据库、插件与 WebView 缓存，不写入系统用户目录。",
      en: "Isolate SQLite, IPC tokens, plugins, and WebView cache without touching OS user directories.",
    },
    sections: {
      "zh-CN": [
        {
          heading: "解析优先级",
          paragraphs: [
            "ADM 按以下顺序决定数据目录位置：1) 启动参数 --data-dir；2) 环境变量 ADM_DATA_DIR；3) 同级目录存在空的 portable.flag 文件（隔离至 <exe_dir>/data/）。",
            "开启便携模式后，adm.db、ipc_token、锁文件、本地插件目录（plugins/）和 WebView 缓存均严格收敛在目标目录中，适合 U 盘随身携带或多环境测试。",
          ],
          code: {
            language: "bash",
            content: `# 方式一：放置空标记文件
touch ./portable.flag

# 方式二：显式指定隔离数据目录
./adm-desktop --data-dir /path/to/portable-data`,
          },
        },
      ],
      en: [
        {
          heading: "Resolution Precedence",
          paragraphs: [
            "ADM resolves its runtime directory in strict priority: 1) --data-dir CLI flag; 2) ADM_DATA_DIR environment variable; 3) an empty portable.flag next to adm-desktop and adm-daemon (isolates under <exe_dir>/data/).",
            "All SQLite state, IPC bearer tokens, user plugins, and WebView caches stay self-contained inside that directory.",
          ],
          code: {
            language: "bash",
            content: `# Option 1: create empty flag beside binaries
touch ./portable.flag

# Option 2: explicit data directory flag
./adm-desktop --data-dir /path/to/portable-data`,
          },
        },
      ],
    },
  },
  {
    slug: "browser-extension",
    title: {
      "zh-CN": "5 浏览器 MV3 扩展",
      en: "5-Browser MV3 Extension",
    },
    summary: {
      "zh-CN": "构建与安装 Chrome、Edge、Brave、Opera 与 Firefox 的 Manifest V3 捕获扩展。",
      en: "Build and register the unified Manifest V3 extension for Chrome, Edge, Brave, Opera, and Firefox.",
    },
    sections: {
      "zh-CN": [
        {
          heading: "构建双目标扩展包",
          paragraphs: [
            "仓库内 extension/ 零外部 npm 运行时依赖，直接通过 Node.js 脚本构建 Chromium 与 Firefox 两套符合 MV3 CSP 规范的扩展目录。",
          ],
          code: {
            language: "bash",
            content: `node extension/build.mjs
# 产物：
#   extension/dist/chromium/ -> Chrome / Edge / Brave / Opera 开发者模式加载
#   extension/dist/firefox/  -> Firefox about:debugging 临时加载

# 注册 Native Messaging Host 兜底通道
cargo run -p adm-daemon -- install-native-host --browser all --extension-id "<YOUR_EXTENSION_ID>"`,
          },
        },
        {
          heading: "捕获热键与媒体嗅探",
          paragraphs: [
            "按住 Alt 点击链接可临时绕过接管，按住 Alt+Shift 可强制交给 ADM 下载。面对 HLS/DASH 页面时，扩展使用无损非侵入嗅探并通过 Shadow DOM 浮层提供清晰度与字幕选择。",
          ],
        },
      ],
      en: [
        {
          heading: "Build Dual-Target MV3 Packages",
          paragraphs: [
            "The zero-dependency extension/ directory builds both Chromium and Firefox MV3 artifacts strictly complying with Manifest V3 CSP.",
          ],
          code: {
            language: "bash",
            content: `node extension/build.mjs
# Outputs:
#   extension/dist/chromium/ -> Load unpacked in Chrome / Edge / Brave / Opera
#   extension/dist/firefox/  -> Load temporary add-on in Firefox (about:debugging)

# Register Native Messaging Host fallback
cargo run -p adm-daemon -- install-native-host --browser all --extension-id "<YOUR_EXTENSION_ID>"`,
          },
        },
        {
          heading: "Hotkeys & Non-Destructive Media Sniffing",
          paragraphs: [
            "Hold Alt to bypass capture or Alt+Shift to force capture. Streaming manifests render inside an isolated Shadow DOM overlay without mutating host page styles.",
          ],
        },
      ],
    },
  },
  {
    slug: "plugin-authoring",
    title: {
      "zh-CN": "插件开发与沙箱契约",
      en: "Plugin Authoring & Sandbox Contracts",
    },
    summary: {
      "zh-CN": "使用 Draft 2020-12 Schema 编写 declarative、JS/TS 或 Wasm WIT 插件并发布到 ADM Plugin Hub。",
      en: "Author declarative, JS/TS, or Wasm WIT plugins validated by JSON Schema Draft 2020-12 and publish them to ADM Plugin Hub.",
    },
    sections: {
      "zh-CN": [
        {
          heading: "四种运行形态与双轨架构",
          paragraphs: [
            "ADM 插件采用「扩展纯声明式 Capture Rule + adm-daemon 沙箱执行」双轨模型。零代码需求选择 declarative；轻量脚本选择 js 或 ts（由纯 Rust oxc 转译后在 boa_engine 执行）；高性能与多语言逻辑选择 wasm（遵循 WebAssembly Component Model / WIT 规范在 wasmtime 燃料沙箱中运行）。",
          ],
        },
        {
          heading: "最小 manifest.json 示例（IDE 自动补全）",
          paragraphs: [
            "将 $schema 指向本官网托管的 /schemas/plugin/manifest.schema.json 即可在 VS Code 等编辑器获得完整字段提示。",
          ],
          code: {
            language: "json",
            content: `{
  "$schema": "${MANIFEST_SCHEMA_URL}",
  "schema_version": 1,
  "id": "community.example-naming",
  "name": "Example Smart Naming",
  "version": "1.0.0",
  "runtime": "ts",
  "entry": "plugin.ts",
  "host_patterns": ["example.com", "*.example.com"],
  "capabilities": ["capture"]
}`,
          },
        },
        {
          heading: "权限分级与发布审核",
          paragraphs: [
            "在 ADM Plugin Hub 上传 .zip 包后，服务端会立即解压防穿越扫描并执行 Draft 2020-12 校验。未声明敏感权限的插件自动上架；声明 network / fs / process / publish 任一敏感权限的版本将进入审核队列，通过后方对外分发，并在用户桌面端首次加载时再次提示显式授权。",
          ],
        },
      ],
      en: [
        {
          heading: "Four Runtimes & Dual-Track Execution",
          paragraphs: [
            "ADM combines declarative MV3 Capture Rules with adm-daemon sandboxed execution: pure JSON declarative rules, sandboxed JS/TS (oxc + boa_engine), and fuel-metered WebAssembly Component Model (WIT via wasmtime).",
          ],
        },
        {
          heading: "Minimal manifest.json with Live IDE Autocomplete",
          paragraphs: [
            "Point $schema to /schemas/plugin/manifest.schema.json hosted directly by this site for instant Draft 2020-12 autocomplete and validation.",
          ],
          code: {
            language: "json",
            content: `{
  "$schema": "${MANIFEST_SCHEMA_URL}",
  "schema_version": 1,
  "id": "community.example-naming",
  "name": "Example Smart Naming",
  "version": "1.0.0",
  "runtime": "ts",
  "entry": "plugin.ts",
  "host_patterns": ["example.com", "*.example.com"],
  "capabilities": ["capture"]
}`,
          },
        },
        {
          heading: "Tiered Security Review",
          paragraphs: [
            "Uploading a .zip archive triggers Draft 2020-12 validation, path-traversal checks, and SHA-256 hashing on Cloudflare Workers. Zero-permission plugins publish automatically; packages requesting network, fs, process, or publish capabilities enter manual moderation before release.",
          ],
        },
      ],
    },
  },
  {
    slug: "changelog",
    title: {
      "zh-CN": "更新日志",
      en: "Changelog",
    },
    summary: {
      "zh-CN": "跟踪 ADM 引擎、桌面客户端、5 浏览器扩展与插件中心的版本演进。",
      en: "Track releases across the ADM Rust engine, Dioxus desktop client, MV3 extension, and Plugin Hub.",
    },
    sections: {
      "zh-CN": [
        {
          heading: "v0.1.0（2026-12）",
          paragraphs: [
            '• 完成 9-crate 纯 Rust 工作空间（adm-core、adm-media、adm-store、adm-ipc、adm-platform、adm-plugin、adm-daemon、adm-native-host、adm-desktop），升级 Cargo resolver = "3"。',
            "• 落地统一插件平台（ADR-0012）：支持 declarative、js、ts（oxc + boa_engine）与 wasm（wasmtime WIT），内置 builtin.douyin 抖音智能命名插件。",
            "• 上线基于 TanStack Start + Cloudflare Workers + D1 + R2 的 ADM 官网与 Plugin Hub（路线 B 全栈市场）。",
          ],
        },
      ],
      en: [
        {
          heading: "v0.1.0 (2026-12)",
          paragraphs: [
            '• Shipped the 9-crate pure-Rust workspace with Cargo resolver = "3" and Dioxus 0.7 desktop UI.',
            "• Launched the Unified Plugin Platform (ADR-0012) supporting declarative, js, ts (oxc + boa_engine), and wasm (wasmtime WIT), including builtin.douyin.",
            "• Launched the official ADM website and ADM Plugin Hub on TanStack Start + Cloudflare Workers + D1 + R2.",
          ],
        },
      ],
    },
  },
]

export function findDocPage(slug: string): DocPage | undefined {
  return DOC_PAGES.find((page) => page.slug === slug)
}
