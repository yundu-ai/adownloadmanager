# 桌面端采用绞杀者模式并行迁移至 Ironside 底座

顺承 ADR-0001 与 ADR-0004 确立的守护进程/客户端解耦边界，并修订 ADR-0011 与 ADR-0013 的桌面端渲染选型：ADM 桌面端（macOS / Windows / Linux）决定以**绞杀者模式（Strangler Fig）**从 Dioxus 0.7 WebView 壳迁移至纯 Rust GPU 自绘框架 **Ironside**。独立二进制 `apps/desktop-ironside`（`adm-desktop-ironside`）在 Workspace 中与现有 Dioxus 桌面端 `apps/desktop`（`adm-desktop`）并行演进，按领域逐个达到行为对等后，再将桌面正式可执行文件名、打包配置与 CI 切换至 Ironside 壳并移除旧 Dioxus 桌面壳。本决策仅涵盖桌面端；`apps/mobile`、`apps/ohos` 及其共享的 `crates/ui/adm-ui` 保持 ADR-0013 的 Dioxus 0.7 架构，待 Ironside 具备移动端与鸿蒙宿主后再单独立项评估。

## Considered Options

- **在 `apps/desktop` 原地逐文件改写为 Ironside**：避免并行维护两套桌面壳，但 Dioxus WebView 树与 Ironside GPU 组件树无法在同一进程视图内混排，原地改写会导致主分支桌面端在漫长迁移期内持续不可发布、阻塞日常缺陷修复与发版，且中途难以回退。
- **一次性同步迁移桌面、iOS/Android 与 HarmonyOS NEXT 六端**：可以消除长期跨栈差异，但 Ironside 当前仅桌面端宿主完备，移动端与鸿蒙原生壳尚不具备生产替代条件，强行绑定会让桌面端迁移被外部宿主周期无限期拖延。
- **维持 Dioxus Desktop WebView 长期不变**：可继续复用 HTML/CSS 排版，但受系统 WebView 进程内存占用、跨平台 WebView 版本差异（WebKitGTK / WebView2 / WKWebView）以及高频下载进度表刷新开销制约，难以发挥自研 Rust GPU 框架的一致渲染与 Agent 语义化能力。

## Consequences

- **双壳并行与零回归底线**：全部 8 个业务领域迁移完成前，`apps/desktop` 保持可构建、可测试、可发布，用户侧不受迁移中断影响；两套壳通过 `adm-ipc` 连接同一 `adm-daemon` 守护进程，后端协议与数据目录完全共享。
- **行为对等验收标准**：迁移验收以行为对等为准，每个领域在 `apps/desktop-ironside` 中以 Ironside 的 `UiTestHarness` 行为测试替代旧 Dioxus `ssr_renders_` HTML 快照测试，辅以跨平台手动验收清单；样式仅把 `apps/desktop/styles/input.css` 的 Forest & Pale-Lime 配色（浅色 / 深色 / 跟随系统）映射到 Ironside 运行时 `ThemeTokens`，间距与排版采用 Ironside 控件默认规范；国际化直接复用 ADM 纯 Rust `i18n` 模块（`en` / `zh_cn`），由响应式信号触发界面重建。
- **依赖与发版纪律**：迁移过程中若需临时联调尚未发布的 Ironside 能力缺口，本地 `[patch]` 仅保留在迁移分支中，ADM `main` 分支始终依赖正式发布的 Ironside 版本；每批 Ironside 缺口补齐并发布后，及时升级版本并移除迁移分支上的对应 `[patch]`。
- **收尾清理职责**：全量领域验收通过并完成切换后，统一更新 `packaging/`、CI 工作流与脚本指向新桌面壳，并删除旧 Dioxus `apps/desktop` 目录（保留 `apps/mobile`、`apps/ohos` 与 `crates/ui/adm-ui`）。
