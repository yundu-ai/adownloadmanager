# 01: 主题令牌、国际化复用与桌面主壳底座

**What to build:** 为 `apps/desktop-ironside` 建立全部领域共用的主题、国际化、状态与主壳底座。将 `apps/desktop/styles/input.css` 中的 Forest & Pale-Lime 配色体系（浅色 / 深色 / 跟随系统、高对比度预设与可选自定义强调色）转换为 Ironside 运行时 `ThemeTokens`；抽离并直接复用 ADM 现有的纯 Rust `i18n`（`en` / `zh_cn`）、本地偏好 `prefs`、状态机 `DesktopState` / `reducer`、剪贴板监听、提示音播放、更新检查与原生系统打开操作；完善主壳骨架（`TopBar`、`Sidebar`、视图切换、临时通知横幅、更新提示横幅、底部状态栏以及经由 `HostExtensionHooks::on_close_requested` 实现的关闭隐藏到托盘）。

**Blocked by:** None (can start immediately; 实时跟随 OS `ThemeChanged` 与移除 `AppEvent::Tick` 500ms 视口轮询在 `ironside/.scratch/adm-desktop-migration/issues/03-host-system-theme-and-resize-events.md` 发布后接入)

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 将 `apps/desktop/styles/input.css` 中的 Forest & Pale-Lime 语义色板（浅色、深色、高对比度与自定义强调色覆盖）映射为 `ThemeTokens` 构造器，并在 `Light` / `Dark` / `System` 切换时驱动全界面即时重绘；间距与排版沿用 Ironside 控件默认样式
- [x] 复用 ADM 纯 Rust `i18n` 模块（`en` 与 `zh_cn`），以 `Signal<Language>` 驱动主壳与后续全部领域组件响应式切换语言，保持零 Dioxus 依赖
- [x] 将 `apps/desktop` 中纯 Rust 的领域状态与系统服务（`DesktopState` / `reducer`、`prefs` 读写与便携数据目录兼容、`clipboard_monitor`、`sound_player`、`native_ops`、`updater`、SVG 图标定义）以无 Dioxus 耦合方式供 `apps/desktop-ironside` 复用，避免复制两套业务逻辑
- [x] 构建主壳布局骨架：`TopBar`（视图导航与常用动作入口）、可折叠 `Sidebar`（主视图切换入口：任务 / 调度 / 抓取 / 发布 / 账号 / 设置）、主内容区、底部状态栏（任务计数、选中计数、解析后代理与总速率）、更新横幅与可关闭临时通知横幅
- [x] 接入 `HostExtensionHooks::on_close_requested` 实现「关闭窗口隐藏到托盘」与 `close_to_tray` 设置同步；补齐完整托盘菜单动作（显隐主窗、新建下载、切换 **Speed Limiter**、切换剪贴板监听、切换悬浮拖放篮、全部停止、退出）
- [x] 接入 SVG 矢量图标（基于 Ironside 的 **VectorGraphic** / `svg` 子集）替代纯文本按钮占位
- [x] 编写 `UiTestHarness` 行为测试：验证浅色/深色主题令牌切换、中英文切换即时更新壳层文本、侧栏视图导航切换、临时通知/更新横幅关闭与状态栏指标展示
- [ ] 手动验收：桌面运行 `adm-desktop-ironside`，验证 Forest & Pale-Lime 浅色/深色外观、中英文实时切换、关闭隐藏到托盘与托盘恢复聚焦
