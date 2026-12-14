# 六端统一 Dioxus 0.7 工作台架构与移动端进程内引擎边界

顺承 ADR-0001、ADR-0004 与 ADR-0011，为让 ADM 桌面端（macOS / Windows / Linux）与移动端（iOS / Android / HarmonyOS NEXT）在视觉体验上与官网 **Forest & Pale-Lime OKLCH** 终端工作台保持一致，并最大限度复用现有纯 Rust 下载引擎、纯 Rust 混流器、SQLite 存储与协议模型，我们将全端客户端演进为「共享纯 Rust UI 库 + 统一传输抽象 + 平台薄壳」架构：

- **共享 UI 层（`crates/adm-ui`）**：纯 Dioxus 0.7 平台无关组件库，沉淀官网同款 Forest & Pale-Lime OKLCH 色板、动态工作窃取分段条（`W1` / `W2` / `W3` / `W1*` / `W4`）、Worker 指标卡、实时 Daemon Trace 终端、响应式桌面左右分栏与手机主从双页布局，以及与传输介质解耦的 `AdmTransport` trait。
- **桌面端薄壳（`crates/adm-desktop`）**：继续通过本地 WebSocket（`ws://127.0.0.1:17890`）连接独立常驻的 `adm-daemon`，保留浏览器 5 端扩展联动、系统托盘、便携模式、多原生窗口、定时队列、整站抓取、多平台发布与 13 列多列表格视图切换。
- **iOS / Android 薄壳（`crates/adm-mobile`）**：基于 Dioxus 0.7 Mobile 渲染 `adm-ui`，在应用单进程内直接托管 `adm-daemon::DownloadManager` 并通过内存消息通道实现 `AdmTransport`，配合 `adm-platform::MobilePlatform` 隔离沙箱路径与系统分享/通知桥接。
- **HarmonyOS NEXT 薄壳（`crates/adm-ohos` + `packaging/harmonyos/`）**：编译为面向 `aarch64-unknown-linux-ohos` 的 `cdylib` 引擎桥接库，进程内嵌入 `DownloadManager` 并暴露稳定 JSON-RPC C-ABI / NAPI 接口，由 ArkTS + ArkWeb 宿主加载同源 `adm-ui` 样式与交互协议。
- **零 JIT 移动端安全边界**：`crates/adm-plugin` 将 `wasmtime` 收敛至默认开启的 `wasm-runtime` Cargo feature；桌面端保留完整的 TS/JS + WIT Wasmtime 双轨运行，iOS 与 HarmonyOS NEXT 默认关闭 JIT 特性，纯解释运行 `oxc + boa_engine` 站点插件以严守移动平台 W^X 签名策略。

## Considered Options

- **切换至 Tauri v2 + React/Tailwind 复用 `apps/web` 组件**：可直接复用官网前端样式栈，但需要重新维护 Node/pnpm 与 Rust 双工具链、双份 `adm-ipc` 类型镜像，并重写现有 `adm-desktop` 的 80+ 桌面端组件。
- **移动端继续独立拉起后台 `adm-daemon` 子进程 + 本地 TCP WebSocket**：与桌面端通信形态完全一致，但 iOS 沙箱禁止多进程后台常驻守护进程，Android 与鸿蒙也对任意子进程保活有限制，单进程嵌入 `DownloadManager` 才是移动平台合规方案。
- **HarmonyOS NEXT 等待第三方 GUI 框架原生适配**：会导致鸿蒙首批交付受阻；采用「纯 Rust 引擎 `cdylib` + ArkWeb 共享同款 Workbench 界面」可与桌面/iOS/Android 同步交付且保持 100% 引擎与协议一致。

## Consequences

- `adm-core` → `adm-ipc` → `adm-daemon` 补齐 `Segment.stolen_from`、`Segment.worker_id`、探测协议摘要与任务级内存环形 Trace 日志流，让官网展示的分段窃取与实时终端日志在六端均由真实内核状态驱动。
- `adm-desktop` 默认以官网同款深森绿 + 浅青柠 Workbench 作为任务主视图，并保留 13 列表格视图与浅色/经典/高对比度预设一键切换，确保既有桌面用户与集成测试零回归。
- 移动端与鸿蒙壳层通过 `adm-platform::MobilePlatform` 与外部宿主桥接文件导出、后台保活与系统分享，核心下载/混流/校验/断点续传逻辑仍 100% 沉淀在共享 Rust Workspace 中。
