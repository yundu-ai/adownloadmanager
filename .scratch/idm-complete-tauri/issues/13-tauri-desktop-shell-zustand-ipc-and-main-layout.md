# 13: Dioxus 0.7 Desktop 骨架、Rust IPC 响应状态层与现代三段式主界面

**What to build:** 基于 ADR-0011 建立全新纯 Rust 现代跨平台桌面端 `crates/adm-desktop/`（Dioxus 0.7 Desktop，纳入根 Cargo Workspace 直接复用 `adm-ipc` 与 `adm-platform`），打通本地 WebSocket 鉴权通信、守护进程自动拉起、单实例聚焦、系统托盘与任务栏进度，并沿用 `b38CxuajQ`（`mist` + `green` + `small radius`）语义色板落地三态主题体系与全新三段式主窗口界面骨架。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座, 02: 重复链接处理、下载前冲突预检与批量任务管理升级, 08: 滑动窗口 Download Quota、Offer 后台预拉取、安全扫描预设与 CLI 增强

**Status:** ready-for-agent

- [ ] 建立 `crates/adm-desktop/`（Dioxus 0.7 Desktop）并纳入根 Cargo Workspace，直接复用 `adm-ipc` 强类型协议与 `adm-platform` 三端原生能力，支持零双端类型镜像
- [ ] 实现守护进程未启动时自动拉起、单实例窗口聚焦、系统托盘图标与常用快捷菜单（显隐主窗、新建、开关限速、开关剪贴板、悬浮拖放窗、全部停止、退出）以及跨平台窗口/进度状态桥接
- [ ] 建立基于 Dioxus Signals / 响应状态切片的本地 WebSocket 客户端，支持 `seq`/`reply_to` 关联、断线指数退避重连、全量快照水合与高频 `TaskProgress` 增量更新
- [ ] 落地全新现代三段式主窗口：可折叠左侧导航栏（状态视图、**Category**、**Download Queue**/**Sync Queue**、**Grabber Project** 与 **Download Quota** 迷你仪表）、融合操作顶栏（`Ctrl/Cmd+F` 全局搜索、快捷新建/流媒体/批量/抓取入口、限速与配额胶囊）以及主列表视图骨架
- [ ] 采用 `b38CxuajQ`（`mist` + `green` + `small radius`）语义 CSS 变量实现浅色 / 深色 / 跟随系统三态主题、3 套视觉风格预设（现代简洁 / 紧凑经典 / 高对比）、中英双语切换、克制 CSS 微动效与 `prefers-reduced-motion` 尊重策略，且 Rust 状态单测、SSR 渲染测试与 WebSocket E2E 全部通过
