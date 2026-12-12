# 08: 抖音创作者中心人工衔接闭环与官方直传命令预留位

**What to build:** 在统一的 **Publish Task** 与多账号体系内打通抖音发布体验：在 `douyin-open-cli` 公开版尚未开放视频上传子命令的阶段，提供「复制整理好的标题/话题文案 + 系统文件管理器高亮定位本地视频 + 打开抖音创作者中心」的一键人工衔接闭环，并预留官方直传能力开关与命令适配位以便后续零重构切换。

**Blocked by:** 06: 多账号 Publish Account 隔离存储与三适配器扫码认证闭环, 07: Publish Task 多平台多账号拆分与 B 站视频投稿 / 文字动态闭环

**Status:** ready-for-agent

- [ ] 在抖音 **Publish Adapter** 中实现能力探测与路由切换机制：当 `douyin-open-cli` 尚未暴露官方发布子命令（或平台受限）时自动路由至 `douyin_manual_handoff` 通道；保留 `douyin_open_cli` 官方直传执行分支与配置位，待上游 CLI 开放发布命令时可直接按相同 **Publish Task** 契约直传
- [ ] 抖音人工衔接执行闭环：用户确认提交草稿后，守护进程将 **Publish Task** 置为 `PendingManual`，返回规整后的抖音标题与 `#话题` 文案供前端/平台写入剪贴板、调用平台能力在系统文件管理器高亮选中本地视频文件并在默认浏览器打开 `https://creator.douyin.com/`
- [ ] `adm-ipc` 与 `adm-daemon` 支持将 `PendingManual` 状态的抖音 **Publish Task** 标记为 `Published`（可选填已发布作品链接或经 `douyin-open-cli video list` 关联最新作品）、重新触发一键衔接动作或取消标为 `Failed`
- [ ] 当一次统一草稿同时勾选 B 站账号与抖音账号提交时，B 站任务进入后台 `Uploading`、抖音任务进入 `PendingManual`，两者状态与操作完全独立互不干扰
- [ ] 守护进程集成测试（Fake `OsPlatform` + Fake CLI 运行器）覆盖人工衔接动作触发、状态流转（`PendingManual → Published / Failed`）、跨平台同提交拆分以及官方直传分支（模拟能力就绪）两条执行路径
