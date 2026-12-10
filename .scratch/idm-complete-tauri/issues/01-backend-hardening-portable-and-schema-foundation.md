# 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座

**What to build:** 清理既有 Rust 后端中的已知行为缺陷，落地基于标记文件或启动参数的便携模式数据目录解析，并建立下一阶段所需的 SQLite 顺序 Schema 迁移与统一 `adm-ipc` 契约底座，确保所有后续垂直切片可在稳固、全绿的基础之上并行推进。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 修复代理绕过列表中主机模式匹配的参数倒置问题，并确保系统代理（含 macOS/Linux 非 PAC 手动代理）与手动代理统一应用用户绕过列表
- [ ] 修复队列完成电源动作判定：当队列中仍存在 `failed`、`queued`、`active`、`paused`、`quota_paused` 或 `conflict` 状态的 **Download Task** 时不触发关机或睡眠；手动停止队列时同步取消挂起中的电源倒计时
- [ ] 数据目录解析优先识别同目录 `portable.flag` 或 `--data-dir` 启动参数以启用便携模式（数据库、配置、本地 Token 与扩展语言包均落盘于指定目录），未启用时保持原 OS 用户目录行为
- [ ] 将单任务 `completion_action` 等运行时关键状态升级为 SQLite 持久化，并完成新阶段所需的顺序 `schema_version` 迁移表与字段扩展（保留损坏库自动 `.bak` 备份机制）
- [ ] 在 `adm-ipc` 中扩展新阶段核心协议类型与配置字段（脱敏规则覆盖全部新增敏感字段），并通过全仓既有自动化测试与新增回归测试
