# 01: 单实例 adm-daemon、跨平台本地通道与瘦客户端解耦

**What to build:** 建立 `adm-daemon` 作为全系统唯一的单实例常驻后台核心，把桌面 `adm-gui` 与 CLI 彻底改造成通过统一本地 WebSocket JSON 协议通信的瘦客户端，同时抽离 Windows / macOS / Linux 跨平台系统基础层（本地 Socket、单实例锁与可测试的 `OsPlatform` 接缝）以及带版本号的 SQLite 自动迁移机制。完成后，关闭桌面窗口不再中断后台下载，重复打开应用自动聚焦现有实例，且未来替换为 Tauri v2 前端只需对接同一套本地 WebSocket 协议。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] `adm-daemon` 在 Windows、macOS、Linux 三端强制单实例运行；重复启动时检测已有实例并安全退出而不抢占端口或数据库
- [ ] 跨平台本地 Socket 通道（Windows Named Pipe / macOS 与 Linux Unix Domain Socket）可由 `adm-native-host` 与 CLI 自动拉起未运行的 `adm-daemon` 并正常通信
- [ ] `adm-gui` 不再直接持有下载引擎或打开 SQLite，所有任务列表、启停、删除与设置读写全部经由带 Token 鉴权的本地 WebSocket 协议完成，且关闭窗口后后台下载持续运行
- [ ] 引入 `OsPlatform` 平台抽象与内存 Fake 替身，使所有系统级动作可在自动化测试中无副作用验证
- [ ] SQLite 引入 `schema_version` 顺序自动迁移，旧库任务与设置无损升级；损坏数据库自动备份为 `.bak` 后重建
- [ ] 建立首个以 `adm-daemon` 本地 WebSocket + 本地模拟 HTTP 服务器为接缝的端到端集成测试并全部通过
