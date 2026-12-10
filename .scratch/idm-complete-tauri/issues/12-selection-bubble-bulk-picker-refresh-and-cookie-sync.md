# 12: 划词选区浮标、批量选择器增强、POST/Address Refresh 加固与抓取 Cookie 一键同步

**What to build:** 完善浏览器端批量捕获、复杂表单、过期链接续传与站点抓取协同体验：网页划词选中多链接时弹出轻量浮标，批量选择器增加通配符筛选与远程大小预检，加固 POST 缓存与持久化 **Address Refresh** 会话，并提供一键同步当前站点 Cookie 给 **Grabber Project** 的入口。

**Blocked by:** 09: Grabber Project 离线整站镜像、模板系统、高级过滤与定时抓站, 10: Opera 适配、Popup 接管总开关/选轨、双热键与 URL 路径通配排除

**Status:** ready-for-agent

- [ ] 网页划词选中包含多个链接的区域时弹出可关闭的轻量“使用 ADM 批量下载”浮标，点击直接打开预填选中链接的批量选择器
- [ ] 批量选择器支持文件名/URL 通配符过滤、隐藏网页（`.html`）快捷筛选以及批量 `HEAD` 远程文件体积预检
- [ ] **Address Refresh** 会话持久化到 `chrome.storage.session` 避免 MV3 Service Worker 休眠丢失，并在捕获回填时校验来源主机名防止误绑其他标签页下载
- [ ] 优化 POST 下载缓存（提升大小上限、保留关键自定义请求头并原生保留 `multipart/form-data` 表单结构与文件字段）
- [ ] 扩展 Popup 与右键菜单提供“一键同步当前站点 Cookie 到 **Grabber Project**”操作，全部扩展单元测试与双目标（Chromium/Firefox）构建通过
