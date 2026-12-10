# 04: 核心引擎自适应拥塞控制、会话 Cookie、远端 ZIP 预览与时间戳选项

**What to build:** 增强 `adm-core` 与守护进程的核心传输与实用工具能力：为限流站点加入基于 HTTP `429` 与 `Retry-After` 的自适应退避与并发恢复，为重定向链提供任务级隔离 Cookie 保持，支持忽略远端时间戳变动续传、按服务器时间同步本地文件修改时间，以及下载前通过 HTTP Range 轻量预览远端 ZIP 压缩包目录。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座

**Status:** ready-for-agent

- [ ] 下载引擎识别 HTTP `429 Too Many Requests` 并解析 `Retry-After`（秒数或 HTTP 日期），自动退避并收缩活跃连接数，连续稳定传输后逐步恢复至目标并发上限
- [ ] 单个 **Download Task** 在 HTTP 重定向链中自动捕获服务端 `Set-Cookie` 并在后续跳转与分片请求中保持该任务专属会话（不跨任务泄露）
- [ ] 新增“续传时忽略服务器文件修改时间变更”与“按服务器 `Last-Modified` 时间戳设置本地文件修改时间”两项可配置开关并真实生效
- [ ] 提供远端 ZIP 目录预览接口（仅通过尾部 Range 请求解析 End of Central Directory 与 Central Directory，返回文件列表、压缩前后大小而不下载正文）并暴露给 `adm-ipc`
- [ ] 通过本地模拟 HTTP 服务器集成测试完整验证 429 退避、重定向 Cookie、时间戳开关与远端 ZIP 目录预览
