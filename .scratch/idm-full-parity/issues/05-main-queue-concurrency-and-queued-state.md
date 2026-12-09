# 05: 主 Queue 并发控制与 Queued 排队自动接棒

**What to build:** 正式在数据模型、调度器与界面中分离 **Category** 与 **Queue**，引入默认主 **Queue** 的最大同时下载任务数限制：超出并发上限的新建任务自动进入 `Queued` 排队状态，当前活动任务完成、暂停或失败腾出空位后，队列自动按顺序启动下一个排队任务。

**Blocked by:** 01: 单实例 adm-daemon、跨平台本地通道与瘦客户端解耦

**Status:** ready-for-agent

- [ ] 数据库与 IPC 协议正式区分 **Category** 与 **Queue**，系统内置默认主 **Queue** 并可配置最大同时下载任务数
- [ ] 向队列批量添加超过并发上限的 **Download Task** 时，仅启动前 N 个活动任务，其余进入 `Queued` 状态等待
- [ ] 当任意活动任务变为 `Completed`、`Paused` 或 `Failed` 时，队列调度器自动按序拉起下一个 `Queued` 任务
- [ ] 桌面界面清晰展示 `Queued` 状态，支持启动队列、停止队列与查看按队列筛选的任务列表
- [ ] WebSocket 端到端测试验证最大并发数严格生效、任务完成后自动接棒以及守护进程重启后队列状态正确恢复
