# 桌面端 UI 切换至 Dioxus 0.7 Desktop（纯 Rust 统一工作区架构）

顺承 ADR-0001 与 ADR-0004 确立的守护进程/客户端分离边界，我们将全新跨平台现代桌面客户端正式确立为基于 **Dioxus 0.7 Desktop（`crates/adm-desktop/`）** 的纯 Rust 桌面应用（底层使用系统 WebView 渲染现代 HTML/CSS + 沿用 `b38CxuajQ` `mist` + `green` + `small radius` 语义色板与克制桌面级微动效），直接复用 `adm-ipc` 强类型协议与 `adm-platform` 三端原生能力，并继续与独立常驻的 `adm-daemon` 守护进程通过本地 WebSocket JSON 协议通信。

## Considered Options

- **继续在 `egui`（`crates/adm-gui`）中堆叠完整 IDM 级 UI 定制**：虽为纯 Rust，但即时模式 GUI 在多列自由调宽/拖拽排序、亮暗主题与视觉预设、缩略图预览与现代桌面排版体验上开发成本高且质感受限。
- **使用 Tauri v2 + React/TypeScript 前端（已尝试并于早期原型后放弃）**：曾在 `apps/desktop/` 落地早期 React + TypeScript 壳层，但同时维护 Node/pnpm 前端工具链与 Rust 工作区、重复镜像整套 `adm-ipc` TypeScript 类型与打包链路带来额外跨语言摩擦；切换为 Dioxus Desktop 后全仓库回归纯 Rust 单一工具链，同时保留 WebView 现代 CSS 视觉表现力。

## Consequences

- `crates/adm-desktop/` 纳入根 Cargo Workspace，直接共享 `adm-ipc`（消息、DTO、设置、`batch_io`）与 `adm-platform`（单实例锁、便携数据目录、杀软预设、系统集成），彻底消除前后端协议类型双份维护。
- 桌面多窗口（**Download Offer**、悬浮拖放篮、独立进度窗、独立下载完成窗）、系统托盘、原生文件/目录框、后台剪贴板监听与跨平台安装包分发统一在 Rust 生态中闭环实现；待 Dioxus 桌面端全量验收通过后，正式移除旧 `crates/adm-gui/` 与已废弃的 Tauri 过渡目录 `apps/desktop/`。
