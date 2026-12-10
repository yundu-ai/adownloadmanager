# 桌面端 UI 切换至 Tauri v2 + Web 前端架构

顺承 ADR-0001 与 ADR-0004 确立的守护进程/客户端分离边界，我们将桌面端交互界面从纯 Rust 的 `egui`（`adm-gui`）切换为基于 **Tauri v2 + React + TypeScript + Vite + Tailwind CSS + shadcn/ui + Zustand + GSAP** 的全新现代桌面客户端（位于 `apps/desktop/`，`pnpm` 管理），复用 Tauri 生态承担三端安装包打包与基于 GitHub Releases 的自动更新（Quick Update）；视觉与交互按现代桌面端软件规范独立设计，不再受限于 IDM 传统界面样式，同时下载引擎、数据库、调度器与浏览器通信继续完全归属独立的 `adm-daemon` 守护进程，两者通过统一本地 WebSocket IPC 协作。

## Considered Options

- **继续在 `egui` 中堆叠完整 IDM 级 UI 定制**：无跨栈切换成本，但列定制/拖拽、工具栏皮肤、亮暗主题、缩略图预览与复杂表单开发效率低，且对前端背景的维护者不友好。
- **先在 `egui` 补齐功能再二次迁移 Tauri v2**：导致同一批新增交互表单与弹窗（同步队列、流量配额、站点抓取向导、媒体面板配置等）重复实现两次。

## Consequences

- 旧 `adm-gui` 在新 Tauri 桌面端达到完整功能对等并验收通过后正式退场，期间 `adm-daemon` 的 `adm-ipc` 协议作为前后端唯一契约持续演进。
- 桌面窗口原生集成（系统托盘、全局拖放、原生文件对话框、任务栏进度、便携模式数据目录检测）由 Tauri 壳层与 `adm-platform` 协作承接，业务逻辑与状态真相仍完全留在 `adm-daemon`。
