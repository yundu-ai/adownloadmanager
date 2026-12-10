# 08: 滑动窗口 Download Quota、Offer 后台预拉取、安全扫描预设与 CLI 增强

**What to build:** 落地全局滑动时间窗 **Download Quota** 流量配额管控、**Download Offer** 弹窗期一次性直链后台预拉取缓冲、自动探测的本地安全扫描器预设与 `[File]` 占位符兼容，以及面向脚本自动化的增强型跨平台 CLI 命令。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座, 06: 流式低内存流媒体混流与 Live Recording 直播录制管线

**Status:** ready-for-agent

- [ ] 落地持久化滑动时间窗口 **Download Quota**（如每 1 小时上限 X MB）：触达配额后将活跃非豁免任务挂起为 `QuotaPaused` 状态，窗口滑出释放额度后仅自动恢复原 `QuotaPaused` 任务（不拉起用户手动暂停任务），支持按任务勾选“忽略流量配额”
- [ ] 实现 **Download Offer** 单连接后台预拉取（默认可开关，含可配置缓冲上限如 32 MB）：收到可安全预读的 GET Offer 时立即后台写入临时缓冲，确认立即开始时无缝衔接已缓冲字节展开多段加速，拒绝或超时自动清理缓冲文件
- [ ] 下载后处理命令模板同时兼容 `{file}`/`{dir}`/`{category}` 与 `[File]` 占位符，并在平台抽象层提供本机常用杀毒扫描器自动探测预设（Windows Defender `MpCmdRun.exe`、macOS/Linux `clamscan` 等）
- [ ] 增强跨平台 CLI：`download` 与 `media` 子命令支持 `--dir`、`--queue`、`--queued-only`、`--header "K: V"`（可重复）、`--exit-on-complete`，新增 `queue start|stop|list` 子命令
- [ ] 通过端到端集成测试验证滑动配额挂起/恢复/重启持久性、Offer 预拉取无缝续传、后处理占位符与全部新增 CLI 参数
