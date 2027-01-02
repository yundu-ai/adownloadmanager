# Spec: ADM 桌面端并行迁移至 Ironside 底座

**Status:** ready-for-agent

关联决策：ADR-0014（`docs/adr/0014-strangler-migration-desktop-to-ironside.md`）。框架能力缺口见 `ironside/.scratch/adm-desktop-migration/spec.md`。业务术语见 `GLOSSARY.md`。

---

## 问题陈述

ADM 当前桌面客户端 `apps/desktop`（`adm-desktop`）基于 Dioxus 0.7 Desktop WebView 实现，依赖各平台系统 WebView（WKWebView / WebView2 / WebKitGTK）渲染界面，并与 `adm-daemon` 通过本地 WebSocket（`adm-ipc`）通信。随着自研纯 Rust GPU 自绘框架 **Ironside** 补齐文本编辑与 IME、虚拟化表格、模态浮层、右键菜单、外部文件/URL 拖放、SVG 图标子集与运行时主题令牌，试点壳 `apps/desktop-ironside`（`adm-desktop-ironside`）已验证基础任务表、新建下载弹窗、托盘与外部拖放闭环。

现在需要一份清晰的迁移路线与工单拆解，将桌面端的全部业务领域平稳迁移至 `apps/desktop-ironside`，同时确保日常开发与发版不受中断。

## 解决方案与确认决策

遵循 ADR-0014 与两轮架构评审（Q1–Q12）确立的边界：

1. **迁移范围（桌面端专用）**：仅迁移桌面客户端 `apps/desktop`。移动端 `apps/mobile`、鸿蒙 `apps/ohos` 及其共享组件库 `crates/ui/adm-ui` 继续使用 Dioxus 0.7，待 Ironside 提供移动端与鸿蒙宿主后再单独立项。
2. **绞杀者模式并行演进**：`apps/desktop-ironside` 按领域逐步成长，现有 Dioxus 版 `apps/desktop` 在全部领域达成行为对等前保持完整可用；全部对等验收通过后，再将正式桌面可执行文件名、打包配置与 CI 切换到 Ironside 壳，并删除旧 Dioxus 桌面壳。
3. **跨仓工单拆分与联动**：Ironside 框架缺口（位图解码与纹理同步、`WinitHost` 真实多系统窗口、宿主系统主题与尺寸事件）放在 `ironside/.scratch/adm-desktop-migration/`；ADM 桌面领域移植放在本目录，通过 `Blocked by` 显式标注跨仓依赖。
4. **主题与样式边界**：从 `apps/desktop/styles/input.css`（406 行语义变量源，对应编译产物 `assets/tailwind.css` 3,024 行）提取 Forest & Pale-Lime 配色（浅色 / 深色 / 跟随系统，含高对比度预设与强调色覆盖）映射到 Ironside 运行时 `ThemeTokens`；间距与排版沿用 Ironside 控件默认规范。主题移植作为首张前置工单独立交付。
5. **国际化复用**：直接复用 ADM 现有的纯 Rust `i18n` 模块（`en` / `zh_cn`），切换语言时通过 Ironside `Signal` 驱动界面重建。
6. **对等验收标准**：每个领域以 Ironside `UiTestHarness` 行为测试替代旧 Dioxus `ssr_renders_` HTML 快照测试，配合手动验收清单确认交互体验完整可用。
7. **依赖与发版纪律**：迁移期间，本地 `[patch."https://github.com/yundu-ai/ironside"]` 仅允许存在于迁移分支；ADM `main` 分支始终依赖正式发布的 Ironside 版本（当前工作区 `Cargo.toml` 中尚未提交的临时 `[patch]` 应在正式合入 `main` 前切至迁移分支或在 Ironside 0.5.1 发布后移除）。

## 现有试点壳基线（已验证）

`apps/desktop-ironside/` 已包含最小可用试点：
- `src/ipc.rs`、`src/state.rs`、`src/commands.rs`、`src/format.rs`、`src/tray.rs`、`src/app.rs`、`src/ui/{mod,dialog}.rs`、`src/tests.rs`
- 已跑通 WebSocket 连接与指数退避重连、6 列虚拟化任务表、右键菜单、基础新建下载弹窗、`arboard` 剪贴板、`rfd` 选目录、窗口外部拖放、macOS/Windows 托盘图标以及 11 项通过的单元测试（含 3 项 `UiTestHarness` 无头测试）。

## 领域迁移顺序与工单总览

严格按照「主题与壳层底座 → 任务表 → 弹窗 → 设置 → 调度 → 详情面板 → 资源嗅探 → 发布 → 多窗口 → 切换与下线」推进：

| 工单 | 领域 | 依赖（含跨仓阻塞） |
|---|---|---|
| [01](issues/01-theme-i18n-and-shell-foundation.md) | 主题令牌、国际化复用与主壳底座 | None（OS 实时 `ThemeChanged` 与去除尺寸轮询依赖 `ironside/adm-desktop-migration#03`） |
| [02](issues/02-task-table-and-workbench.md) | 任务表、侧栏筛选与 Workbench 视图切换 | 01 |
| [03](issues/03-dialogs.md) | 全部业务弹窗与关机倒计时模态框 | 01, 02 |
| [04](issues/04-settings-center.md) | 设置中心（全部 12 个标签页与脏状态保存栏） | 01, 03 |
| [05](issues/05-scheduler-and-queues.md) | 调度中心（Download Queue、Sync Queue 与 Download Quota） | 01, 02, 03 |
| [06](issues/06-task-inspector-drawer.md) | 任务详情抽屉面板（Segment 条、连接表、校验与压缩包预览） | 01, 02 |
| [07](issues/07-site-grabber.md) | 资源嗅探与站点抓取（Grabber Project 向导与结果视图） | 01, 02, `ironside/adm-desktop-migration#01`（缩略图网格） |
| [08](issues/08-creator-publish-and-accounts.md) | 创作发布中心与发布账号（含扫码登录二维码位图） | 01, 03, `ironside/adm-desktop-migration#01` |
| [09](issues/09-multi-window-and-drop-target.md) | 真实多系统子窗口（Download Offer、悬浮拖放篮、独立进度窗、完成窗） | 01, 02, 03, `ironside/adm-desktop-migration#02` |
| [10](issues/10-cutover-and-dioxus-desktop-retirement.md) | 全量对等验收、二进制切换、打包更新与 Dioxus 桌面壳下线 | 01–09 |

## 测试与验收决策

- **自动化行为测试（主接缝）**：使用 `ironside_widget::UiTestHarness` 挂载领域视图或 `RootView`，注入 `adm_ipc::MessageBody` 状态快照与指针/键盘/IME/拖放输入，断言渲染文本、浮层状态、选中集合以及发往 `IpcClient` 桩队列的 `MessageBody` 命令，完整替代既有 `ssr_renders_` 断言。
- **核心状态与纯逻辑复用**：将 `apps/desktop/src/` 中与 Dioxus 无关的纯 Rust 模块（`i18n/`、`prefs.rs`、`state/`、`format.rs`、`headers.rs`、`clipboard_monitor.rs`、`sound_player.rs`、`native_ops.rs`、`updater.rs`）收敛为共享内部模块或复用到 `apps/desktop-ironside`，保留既有状态机 reducer 与属性测试覆盖。
- **手动验收清单**：每张领域工单附带桌面手动验收项，覆盖 macOS / Windows / Linux 真实渲染、中英文切换、浅色/深色/跟随系统主题切换、快捷键与托盘行为。
