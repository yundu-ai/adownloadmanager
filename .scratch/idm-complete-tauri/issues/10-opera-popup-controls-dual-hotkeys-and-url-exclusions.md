# 10: Opera 适配、Popup 接管总开关/选轨、双热键与 URL 路径通配排除

**What to build:** 将浏览器扩展与平台注册升级至完整覆盖 Chrome / Edge / Brave / Opera / Firefox 五大现代浏览器；在扩展 Popup 顶部提供一键启停全局接管开关并直接支持流媒体多轨画质/音轨/字幕选择；扩展与守护进程热同步双自定义热键、域名与 URL 路径通配排除规则以及浏览器代理配置透传。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座, 05: 完整 JS PAC 引擎、分协议代理、407 代理认证与目录级 Site Login / FTP 增强, 08: 滑动窗口 Download Quota、Offer 后台预拉取、安全扫描预设与 CLI 增强

**Status:** ready-for-agent

- [ ] 平台注册层与扩展识别层补齐 Opera（Windows / macOS / Linux 三端 Native Messaging 清单路径与浏览器上报标识），使 5 大浏览器一键安装/卸载均正常生效
- [ ] 扩展 Popup 顶部新增一键暂停/恢复全局接管开关（持久化跨 Service Worker 休眠），并在 Popup 流媒体列表中直接触发探测并展示清晰度、音轨与字幕选择后发起下载
- [ ] 支持分别自定义“强制接管”与“跳过接管”两组热键（由守护进程热推送实时生效），排除规则同时支持域名通配与完整 URL 路径通配模式（如 `https://host/path/*.bin`）
- [ ] 扩展在权限范围内读取浏览器代理配置并随 **Download Offer** 与媒体下载请求透传给守护进程，配套纯 JS 单元测试全部通过
