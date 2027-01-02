# 06: 任务详情抽屉面板（InspectorDrawer）移植

**What to build:** 在 `apps/desktop-ironside` 中完整移植 `apps/desktop/src/components/inspector/` 任务详情抽屉面板，提供单任务的实时 **Segment** 分段进度与工作窃取可视化、连接详情表、文件哈希校验面板以及 ZIP 归档远程/本地内容预览与按条目提取能力。

**Blocked by:** 01, 02

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 移植 `InspectorDrawer` 容器：在任务表与 Workbench 视图右侧展开/收起，跟随当前选中任务同步刷新，支持关闭按钮与 `Escape` 键关闭
- [x] 移植 `SegmentBar`：将任务的 **Segment** 列表（含字节区间 `[start, end)`、进度占比、`worker_id` 与 `stolen_from` 工作窃取来源标记）按 Forest & Pale-Lime 语义色绘制为分段进度条，并兼容 **Media Stream** / **Live Recording** 的 **Media Fragment** 状态摘要
- [x] 移植 `ConnectionTable`：展示各并发 Worker 连接的状态、当前区间、已下载字节、实时速率与重试/错误信息
- [x] 移植 `ChecksumPanel`：支持触发 MD5 / SHA-1 / SHA-256 校验、输入期望摘要比对并明确展示通过/不匹配结果
- [x] 移植 `ZipPreviewPanel`：请求并展示 ZIP 归档目录树/条目列表、压缩前后大小，支持勾选条目并触发局部下载或解压提取
- [x] 编写 `UiTestHarness` 行为测试：验证打开与切换选中任务时抽屉实时更新、**Segment** 条与连接表数据渲染、哈希比对状态反馈、ZIP 列表渲染与选择提交以及 `Escape` 关闭
- [ ] 手动验收：桌面在活跃多连接下载任务上打开详情抽屉，观察分段进度动态推进、完成文件哈希校验与 ZIP 预览
