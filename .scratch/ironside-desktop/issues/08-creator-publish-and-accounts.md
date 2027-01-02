# 08: 创作发布中心与发布账号（Publish & Accounts）移植

**What to build:** 在 `apps/desktop-ironside` 中完整移植 `apps/desktop/src/components/publish/` 创作发布领域，包括 **Publish Task** 发布中心列表视图（`center_view`）、**Publish Account** 与 **Publish Adapter** 账号管理视图（`accounts_view`）、视频/动态投稿草稿弹窗（`draft_dialog`，含本地封面图选择与预览）以及扫码登录弹窗（`qr_modal`，基于 Ironside 位图能力渲染本地 PNG 二维码并保留 ASCII 文本降级）。

**Blocked by:** 01, 03, `ironside/.scratch/adm-desktop-migration/issues/01-bitmap-decode-and-texture-sync.md`

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 移植 `PublishWorkbench`（`center_view`）：按状态/平台筛选展示 **Publish Task** 列表、关联来源文件、目标 **Publish Account**、投稿进度与结果链接/错误诊断，支持新建投稿、人工确认/执行发布、重试、打开结果页与删除记录
- [x] 移植 `PublishDraftDialog`（接入中央 `DialogHost`）：支持从已完成的 **Download Task** 成品或本地文件创建/编辑 **Publish Task**，选择目标平台与 **Publish Account**、编辑标题/简介/标签/分区等元数据、通过 `rfd` 选择本地封面图（`jpg` / `jpeg` / `png`）并使用 Ironside 位图解码展示封面预览
- [x] 移植 `AccountsWorkbench`（`accounts_view`）：按 **Publish Adapter**（含内置与 **Plugin** 扩展提供）分组展示已绑定的多实例 **Publish Account**、登录态状态与默认发布偏好，支持新增账号、触发扫码/会话登录、刷新状态、设置默认账号与解绑
- [x] 移植 `QrAuthModal`：订阅 `PublishAccountAuthEvent` 生命周期（`qr_ready`、`polling`、`authenticated`、`timeout`、`cancelled`、`error`、`unsupported`），通过 Ironside PNG 解码与纹理同步直接渲染 `qr_image_path` 对应本地二维码图片，同时保留 `qr_text` 等宽字符二维码降级显示以及取消登录/重试按钮
- [x] 编写 `UiTestHarness` 行为测试：验证发布任务列表筛选与操作、草稿表单校验与提交、多账号状态渲染以及 `QrAuthModal` 在各认证状态下的图片 alt-text/ASCII 渲染与取消/重试 `MessageBody` 发送
- [ ] 手动验收：桌面触发发布账号扫码登录确认 PNG 二维码清晰显示、选择封面图预览并完整走通一次投稿草稿保存与状态刷新
