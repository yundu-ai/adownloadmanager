# 04: 参数化外部 CLI 运行器与原生二进制工具托管底座

**What to build:** 建立统一、安全、可测试的外部 CLI 工具治理与执行基础设施：守护进程能够在不经过系统 Shell 的前提下探测、按需托管下载（含 SHA256 完整性校验）并受控运行 `biliup`、`douyin-open-cli`、`yt-dlp` 与 `bilibili-cli`，同时在便携模式下将托管工具统一收口到 ADM 数据目录中。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 在 `adm-platform` / `adm-daemon` 建立统一的无 Shell 参数化外部进程运行器抽象（支持逐参数传参、可隔离环境变量注入、超时控制、取消信号终止与逐行 stdout/stderr 流式解析），并提供内存 Fake 实现作为高层离线测试接缝
- [ ] 实现外部工具发现优先级：用户自定义路径覆盖 → `<ADM数据目录>/tools/<tool_name>/` 托管目录（自动跟随 `--data-dir` / `portable.flag` 便携模式）→ 系统 `PATH`，并能解析并上报各工具版本号与可执行状态
- [ ] 实现原生单文件二进制（`biliup`、`douyin-open-cli`、`yt-dlp`）的按 OS/Arch 托管下载、SHA256 校验与原子替换升级流程（校验失败拒绝落盘并清理临时文件），通过 `adm-ipc` 广播下载与校验实时进度
- [ ] 运行时准确识别上游平台限制（例如 Linux `arm64` 下 `douyin-open-cli` 设备 SDK 受限状态）及 `bilibili-cli` 的 Python ≥ 3.10 与 `bili` 命令可用性，经 `adm-ipc` 返回结构化状态与一键安装指引命令
- [ ] 守护进程集成测试（本地模拟工具发行服务器 + Fake 运行器）端到端验证正常安装、SHA256 不匹配拒收、自定义路径覆盖、便携目录切换、超时/取消终止以及平台限制上报
