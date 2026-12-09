# 站点与代理凭据直接本地持久化存储（不接入系统密钥链）

**Site Login** 与代理账号密码直接存储在用户本地的 SQLite 配置数据库中（仅做轻量本地混淆或明文存储，不依赖操作系统原生密钥链），优先保证个人桌面客户端的零配置便携性与 Windows / macOS / Linux 三端行为完全一致。

## Considered Options

- **接入三端操作系统密钥链（Windows Credential Manager / macOS Keychain / Linux Secret Service）**：本地数据库不落盘密码，安全性更高，但在 Linux 多桌面环境（无头或未启 Secret Service 守护进程）下极易出现兼容性报错，且不利于用户直接迁移备份本地配置目录。

## Consequences

- 用户备份或迁移 ADM 本地数据目录时，站点与代理凭据随配置一并完整保留，三端无额外密钥链权限弹窗或环境依赖。
- 必须确保日志输出、诊断导出与 IPC 广播事件中对密码字段做脱敏处理，避免意外泄露到日志文件或前端调试台。
