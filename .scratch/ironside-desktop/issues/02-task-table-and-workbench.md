# 02: 任务表、侧栏筛选与 Workbench 视图移植

**What to build:** 在 `apps/desktop-ironside` 中完整移植 ADM 桌面端的核心任务视图（对应 `apps/desktop/src/components/tasks/`、`components/shell/{sidebar,top_bar,quota_gauge,toolbar_customizer}.rs` 以及 `TaskViewMode::Workbench` 与 `TaskViewMode::Table` 切换）。支持全部 13 列虚拟化 **Download Task** 表格、列显隐与列宽自定义弹层、排序、搜索过滤、全局快捷键、多选批量操作、完整右键菜单、侧栏按状态/**Category**/**Download Queue**/**Sync Queue** 筛选与实时计数、**Download Quota** 仪表条、工具栏自定义以及深森绿 Workbench / 表格双视图切换。

**Blocked by:** 01

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 移植完整 13 列虚拟化任务表（对齐 `apps/desktop/src/components/tasks/{table,row}.rs` 全部列定义与格式化规则），支持点击表头升/降序排序、列宽调整、单选与多选（Ctrl/Cmd、Shift 范围选与 `Ctrl/Cmd+A` 全选可见项）
- [x] 移植列配置弹层（`columns_popover`），支持勾选显示/隐藏列并持久化到 `prefs`
- [x] 移植完整任务右键菜单（`context_menu`）：开始/恢复、暂停、重新下载/**Address Refresh** 入口、打开文件、打开所在目录、任务属性、详情抽屉、打开独立进度窗、修改保存目录、移入队列、复制链接、删除任务/含本地文件删除，以及按任务状态动态禁用不可用项
- [x] 移植侧栏筛选树与实时计数（全部、下载中、排队、已完成、已暂停、失败、各 **Category** 分组、各 **Download Queue** / **Sync Queue** 与待处理 **Download Offer** 提示），以及侧栏/顶栏 **Download Quota** 仪表条与 **Speed Limiter** 快捷开关
- [x] 移植工具栏自定义弹层（`toolbar_customizer`），允许按偏好显隐常用动作按钮并持久化
- [x] 移植 `TaskViewMode::Workbench` 与 `TaskViewMode::Table` 一键切换与持久化，在 Workbench 视图中呈现任务列表、选中任务动态 **Segment** 分段窃取进度条、Worker 指标卡与实时 Daemon Trace 日志流
- [x] 移植主壳全局快捷键：`Ctrl/Cmd+F` 或 `/` 聚焦搜索框、`Ctrl/Cmd+A` 全选可见任务、`Delete` 唤起删除确认、`Escape` 按优先级依次关闭弹窗 → 关闭详情抽屉 → 清空搜索框
- [x] 编写 `UiTestHarness` 行为测试：1,000 行虚拟化渲染与 1Hz 进度刷新、按状态与 **Category** 筛选、搜索过滤、列显隐切换、多选 + 右键菜单发出正确 `MessageBody`、快捷键交互及 Workbench/Table 视图切换
- [ ] 手动验收：桌面连接真实 `adm-daemon`，验证高频下载刷新流畅度、右键菜单打开目录、拖入文件/URL 唤起新建弹窗、Workbench 与 13 列表格视图切换
