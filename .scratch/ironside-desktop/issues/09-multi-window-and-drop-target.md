# 09: 真实多系统子窗口与悬浮拖放篮移植

**What to build:** 基于 Ironside `WinitHost` 的真实多系统窗口能力，在 `apps/desktop-ironside` 中完整移植 `apps/desktop/src/windows/` 的 `WindowManager`、`WindowBridge` 与全部 4 类独立操作系统子窗口：**Download Offer** 确认窗（含重复任务确认子视图）、置顶无边框悬浮拖放篮（`DropTargetWindow`）、独立下载进度窗（`ProgressWindow`）与下载完成提示窗（`CompleteWindow`），并与主壳的 reducer 生命周期触发及子窗口回传指令闭环联动。

**Blocked by:** 01, 02, 03, `ironside/.scratch/adm-desktop-migration/issues/02-winit-multi-window-host.md`

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 移植 `WindowManager` 与 `WindowBridge`：维护 `WindowKey`（`Offer(id)`、`DropTarget`、`Progress(task_id)`、`Complete(task_id)`）与 Ironside `WindowHandle` 的双向去重映射；已打开窗口再次触发时直接聚焦已有实例，支持主壳状态增量广播与子窗口回传 `WindowHostCommand`
- [x] 移植 **Download Offer** 确认窗（`offer/mod.rs`、`offer/duplicate.rs`）：置顶、可调整大小、带最小尺寸约束；展示来源页面、文件名、大小、**Category**、保存目录、队列选择及重复任务冲突处理，用户确认入队或拒绝退回浏览器后自动关闭对应子窗口
- [x] 移植悬浮拖放篮（`drop_target.rs`）：置顶、无边框（`decorations = false`）、不可缩放固定小窗；支持按住窗口拖拽移动（`drag_window`）、接收操作系统 **ExternalDrop** 文件与 URL 拖入直接新建下载、快捷显示总速率与切换 **Speed Limiter**、右键/按钮聚焦主窗或隐藏拖放篮（同步 `drop_target_enabled` 设置）
- [x] 移植独立进度窗（`progress.rs`）：支持按 `progress_start_minimized` 偏好启动最小化、动态更新系统窗口标题（百分比与速率）、展示当前任务 **Segment** 条/速率/剩余时间、暂停/恢复/取消控制以及勾选「启动时最小化」本地偏好
- [x] 移植下载完成窗（`complete.rs`）：在 `show_complete_window` 开启且非静默模式时自动弹出，展示成品路径与大小，提供打开文件、打开目录、在主窗口中定位与关闭按钮
- [x] 接入主壳退出清理与 reducer `ApplyOutcome` 自动触发（新邀约打开、邀约已决自动关窗、任务启动自动开进度窗、任务完成自动开完成窗、退出应用时 `close_all` 销毁全部子窗口）
- [x] 编写 `UiTestHarness` 与多窗口路由单元测试：验证 4 类子窗口组件的无头渲染与交互命令输出、`WindowManager` 去重与关闭清理、以及 `ApplyOutcome` / `WindowHostCommand` 状态流转
- [ ] 手动验收：桌面验证浏览器捕获触发独立置顶 **Download Offer** 窗、拖动无边框置顶悬浮拖放篮并拖入文件/URL、同时打开多个任务独立进度窗以及下载完成自动弹窗
