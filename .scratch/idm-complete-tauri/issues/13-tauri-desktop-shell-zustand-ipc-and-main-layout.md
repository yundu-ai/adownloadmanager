# 13: Tauri v2 桌面端骨架、Zustand IPC 状态层与现代三段式主界面

**What to build:** 基于 ADR-0007 建立全新现代跨平台桌面端应用（Tauri v2 + React + TypeScript + Vite + Tailwind CSS + shadcn/ui + Zustand + GSAP，`pnpm` 管理），打通本地 WebSocket 鉴权通信、守护进程自动拉起、单实例聚焦、系统托盘与任务栏进度，并落地三态主题体系与全新三段式主窗口界面骨架。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座, 02: 重复链接处理、下载前冲突预检与批量任务管理升级, 08: 滑动窗口 Download Quota、Offer 后台预拉取、安全扫描预设与 CLI 增强

**Status:** ready-for-agent

- [ ] 建立独立 Tauri v2 桌面应用工作区，使用 `pnpm` 管理 React + TypeScript + Vite + Tailwind CSS + shadcn/ui + Zustand + GSAP 依赖，并与 `adm-ipc` 协议建立强类型 TypeScript 契约映射
- [ ] 实现守护进程未启动时自动拉起、单实例窗口聚焦、系统托盘图标与常用快捷菜单（显隐主窗、新建、开关限速、开关剪贴板、悬浮拖放窗、全部停止、退出）以及跨平台系统任务栏下载总进度指示
- [ ] 建立分领域切片的 Zustand Store 实时消费 WebSocket 进度流与快照，支持断线自动重连与高频进度 60fps 细粒度订阅不抖动
- [ ] 落地全新现代三段式主窗口：可折叠左侧导航栏（状态视图、**Category**、**Download Queue**/**Sync Queue**、**Grabber Project** 与 **Download Quota** 迷你仪表）、融合标题栏的操作顶栏（`Ctrl/Cmd+F` 全局搜索、快捷新建/批量/抓取入口、限速与配额胶囊）以及主列表视图骨架
- [ ] 实现浅色 / 深色 / 跟随系统三态主题、3 套视觉风格预设（紧凑经典 / 现代简洁 / 高对比）、中英双语切换与 GSAP 动画全局 `prefers-reduced-motion` 尊重策略，且 Vitest 契约单测通过
