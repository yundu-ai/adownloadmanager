# 05: 完整 JS PAC 引擎、分协议代理、407 代理认证与目录级 Site Login / FTP 增强

**What to build:** 全面升级网络代理、认证与 FTP 传输栈：将 PAC 代理升级为支持完整 JavaScript 语法、真实 `dnsResolve()` 与多指令故障回退的运行时；支持 HTTP/HTTPS/FTP/SOCKS5 分协议独立代理与按任务透传浏览器代理；补齐代理 407 Digest/NTLM 认证、UTF-8 Digest 凭据、目录级 **Site Login** 匹配以及 FTP 主动模式、FTP 代理与控制连接复用。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座

**Status:** ready-for-agent

- [ ] PAC 求值器接入嵌入式 JavaScript 引擎并注入完整 PAC 宿主函数（含真实 `dnsResolve()`、`myIpAddress()`、`isInNet()` 等），可正确求值含顶层规则表/辅助函数的真实复杂 PAC 脚本，并按分号指令链支持故障回退
- [ ] 支持按协议分别配置独立代理（HTTP / HTTPS / FTP / SOCKS5），并支持接收浏览器扩展透传的任务级代理配置
- [ ] 代理连接支持 `407 Proxy Authentication Required` 的 Digest 与 NTLMv2 质询认证；修复 HTTP Digest 的 UTF-8 `username*` 编码以及 FTP URL 凭据的百分号解码
- [ ] **Site Login** 支持“域名 + 目录路径前缀”精细匹配，按域名特异度优先、同域下最长路径前缀优先的规则注入凭据
- [ ] FTP 引擎补齐主动模式（PORT/EPRT）、经由 FTP 代理下载以及跨分片控制连接复用，通过模拟代理/认证/FTP 服务器端到端验证
