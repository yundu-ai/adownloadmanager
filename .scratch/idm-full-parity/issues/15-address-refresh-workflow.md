# 15: Address Refresh（过期链接扩展联动续传）

**What to build:** 完整复刻 IDM 处理网盘与临时签名直链过期的杀手级能力 **Address Refresh**：当未完成的直链或 **Media Stream** 任务因 403/410 过期中断时，右键点击“刷新下载地址”自动打开原来源页并让浏览器扩展进入等待捕获该任务新链接状态，用户重新点下载后扩展自动把新 URL、新 Cookie 与新 Headers 回填给原任务，保留本地已下载的 **Segment** 或 **Media Fragment** 无缝续传；同时也支持在任务属性里手动粘贴新 URL 续传。

**Blocked by:** 07: 三端系统托盘常驻、原生目录框与主列表右键完整操作, 12: Media Fragment 逐片落盘断点续传与 DASH SegmentBase 支持, 14: 浏览器扩展升级：通用嗅探、Shadow DOM 视频悬浮条与 JSON Site Rule 热更新

**Status:** ready-for-agent

- [ ] 任务右键菜单与属性页提供 **Address Refresh** 入口：向 `adm-daemon` 发起刷新会话、自动打开原 `Referer` 来源网页，并通知扩展进入指向该 `task_id` 的短暂捕获模式
- [ ] 扩展在捕获模式下拦截到新的文件下载或视频流时，不创建新任务，而是将新 URL、Cookie、Referer 与 Headers 回传更新原 **Download Task** 并自动恢复续传
- [ ] 续传时完整保留本地已有 `.admpart` + 断点 **Segment** 或已落盘 **Media Fragment**，仅补下剩余字节或切片
- [ ] 任务属性页同样支持手动编辑替换 URL 与请求头后继续断点续传，并支持随时取消等待中的刷新捕获状态
- [ ] 端到端测试模拟原链接返回 403 失效后通过 **Address Refresh** 切换至新链接续传，验证最终文件字节 100% 完整且未重复下载已完成的区间/切片
