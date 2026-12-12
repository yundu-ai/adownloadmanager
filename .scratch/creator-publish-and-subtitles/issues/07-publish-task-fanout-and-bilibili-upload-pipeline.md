# 07: Publish Task 多平台多账号拆分与 B 站视频投稿 / 文字动态闭环

**What to build:** 打通持久化的 **Publish Task** 状态机、统一草稿提交拆分以及 B 站视频投稿与文字动态发布全链路：用户可从已完成视频 **Download Task**（或勾选下载完成自动弹草稿）或任意本地单/多 P 文件发起投稿，选定多个目标平台及对应 **Publish Account** 后拆分为独立后台任务执行，并由 `biliup` 实时回传上传进度，支持取消、失败重试及 `bilibili-cli` 文字动态收发。

**Blocked by:** 06: 多账号 Publish Account 隔离存储与三适配器扫码认证闭环

**Status:** ready-for-agent

- [ ] `adm-store` 顺序迁移新增 `publish_tasks` 表并扩展 `tasks.open_publish_draft_on_complete` 标记；实现完整 **Publish Task** 生命周期状态机（`Draft → Queued → Uploading → Published / Failed`）及守护进程重启后的未完成任务状态收敛恢复
- [ ] 实现统一草稿提交与自动拆分接口：支持关联来源 **Download Task**（自动预填本地成品路径、标题、来源页转载 URL 及关联侧车/软字幕检测标记）或任意本地单/多 P 视频文件，按选定的多平台与多个 **Publish Account** 拆分为各自独立的 **Publish Task** 且强制人工确认后方可入队执行
- [ ] 当勾选了 `open_publish_draft_on_complete` 的视频 **Download Task** 完成时，`adm-daemon` 广播预填草稿触发事件通知桌面端弹出审核窗，绝不绕过人工确认静默发布
- [ ] 接入 `biliup` 投稿执行适配器：映射并传递标题、分区（`tid`）、标签（`tag`）、简介、封面（`--cover`）、自制/转载（`--copyright` 与 `--source`）、定时发布（`--dtime`）、上传线路与多 P 文件列表，实时解析上传进度与末尾日志通过 `adm-ipc` 广播，支持取消上传、失败重试及保存投稿成功后的远端稿件 ID/链接；关闭桌面客户端时上传在 `adm-daemon` 中持续完成
- [ ] 接入 `bilibili-cli` 纯文本动态能力：支持绑定指定 B 站 **Publish Account** 发布与删除纯文本动态并记录对应 **Publish Task** 结果
- [ ] 守护进程 WebSocket IPC 集成测试（Fake CLI 运行器）覆盖统一草稿跨账号拆分、单账号失败不影响其他任务、实时进度广播、取消与重试、下载完成草稿事件以及 B 站文字动态发布与删除
