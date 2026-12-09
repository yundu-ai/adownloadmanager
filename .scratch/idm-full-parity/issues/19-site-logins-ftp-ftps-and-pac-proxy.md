# 19: Site Login 凭据管理、FTP/FTPS 传输与 PAC 自动代理

**What to build:** 补齐企业与专业网络场景所需的协议、认证与代理拼图：实现 **Site Login** 域名凭据在本地 SQLite 的增删改查管理（遵循 ADR-0005 不接系统密钥链，但日志与 IPC 广播严格脱敏）；新增标准 FTP 与 FTPS（TLS 加密）下载后端（支持匿名/账号登录、`REST` 断点续传与多连接分段）；支持 PAC 自动代理脚本求值与按域名配置的代理例外列表。

**Blocked by:** 02: Category 独立归档目录、.admpart 临时写入与同名冲突策略, 03: 真实双层 Speed Limiter（全局共享总带宽 + 单任务独立限速）, 04: POST 表单下载、HTTP 认证、按域名限连与连接假死自愈

**Status:** ready-for-agent

- [ ] 选项页支持增删改查 **Site Login**（域名匹配、HTTP/FTP 协议、用户名、密码），发起匹配域名的任务时自动注入凭据，且所有日志与诊断输出对密码字段脱敏
- [ ] 下载引擎支持 `ftp://` 与 `ftps://` 协议，支持匿名与账号密码登录、`SIZE`/`REST` 断点续传、多连接分段以及双层 **Speed Limiter**
- [ ] 代理模块支持 PAC 自动代理脚本（本地路径或 HTTP URL，自动检测系统 PAC）与按域名通配符配置的代理例外列表（Bypass List）
- [ ] 集成测试使用本地模拟 FTP 服务器与 PAC 脚本用例，验证 FTP/FTPS 分段续传、**Site Login** 自动匹配脱敏与 PAC/例外路由选择
