# 06: 多账号 Publish Account 隔离存储与三适配器扫码认证闭环

**What to build:** 在 `adm-daemon` 中落地支持单平台多账号独立隔离的 **Publish Account** 管理与 **Publish Adapter** 认证体系：用户可为 B 站与抖音各自添加、命名、设默认、扫码登录、刷新状态与删除多个创作者账号，各账号会话凭据按目录严格隔离且兼容便携模式。

**Blocked by:** 04: 参数化外部 CLI 运行器与原生二进制工具托管底座

**Status:** ready-for-agent

- [ ] `adm-store` 顺序迁移新增 `publish_accounts` 表，持久化账号 ID、平台（`bilibili` | `douyin`）、备注名、默认标记、相对隔离目录键、各适配器登录状态、远端 UID/`open_id`、昵称、头像与过期时间，严禁写入 Cookie/Token 原文
- [ ] 每个 **Publish Account** 在 `<ADM数据目录>/publish/accounts/<account_id>/` 下自动创建独立凭据目录（Unix 强制 `0700`/`0600` 权限，删除账号时彻底清理对应目录，完整跟随便携模式目录迁移），所有日志、诊断包与 IPC 广播严格脱敏
- [ ] 实现三适配器按账号隔离的认证与状态查询：
  - `biliup` 适配器：通过 `-u <account_dir>/biliup-cookies.json` 执行扫码登录与有效性检查；
  - `bilibili-cli` 适配器：通过覆写子进程 `HOME`/`USERPROFILE` 至 `<account_dir>/bili-home` 执行扫码登录、`status`/`whoami` 状态同步，并支持与同一 B 站 **Publish Account** 联合绑定管理；
  - `douyin-open-cli` 适配器：通过 `DOUYIN_OPEN_CLI_AUTH_DIR=<account_dir>/douyin-auth` 与 `--key-dir` 执行 `auth login --begin`（返回二维码图路径给前端渲染）→ `--complete`、`auth status`、`auth logout` 及已发布作品列表只读查询
- [ ] `adm-ipc` 暴露完整多账号管理与扫码会话接口（列表、创建、编辑备注、设默认、发起/取消扫码登录、推送二维码与轮询状态、刷新校验、删除账号），处理二维码超时、重复登录与 Linux `arm64` 平台限制提示
- [ ] 守护进程端到端测试（装配 Fake CLI 运行器）验证同平台多账号并发/交替操作时传入各子进程的 `-u`、`DOUYIN_OPEN_CLI_AUTH_DIR`、`HOME` 路径严格隔离无串号，且删除账号后凭据目录被清理干净
