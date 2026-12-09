# 14: 浏览器扩展升级：通用嗅探、Shadow DOM 视频悬浮条与 JSON Site Rule 热更新

**What to build:** 将浏览器扩展升级至接近 IDM 的核心视频捕获体验：摆脱仅靠 `.m3u8`/`.mpd` 后缀的窄嗅探，改为结合 MIME、响应体特征与由 `adm-daemon` 实时下发的声明式 JSON **Site Rule** 多层发现 **Media Stream**；在网页 `<video>` 容器右上角注入样式完全隔离的 Shadow DOM 悬浮下载条，点击直接展开 **Media Variant** 清晰度/音轨下拉菜单（DRM 流灰显提示不支持）；同时修复排除域名通配符（`*.example.com`）并支持桌面端修改规则后实时热推送到所有已连接扩展。

**Blocked by:** 13: Media Variant（清晰度/音轨/字幕）探测选择与 DRM 识别

**Status:** ready-for-agent

- [ ] 页面主世界与后台嗅探不再只依赖 URL 后缀，能够基于 `Content-Type`、响应体特征（`#EXTM3U`、`<MPD` 等）和 JSON **Site Rule** 准确发现 **Media Stream** 与页面标题
- [ ] 在播放页面 `<video>` 右上角挂载隔离的 Shadow DOM 悬浮下载条，随滚动/缩放/全屏自动定位与隐藏，点击展开 **Media Variant** 下拉菜单一键发起下载，DRM 保护流灰显提示不可下载
- [ ] `adm-daemon` 管理并允许用户导入/更新声明式 JSON **Site Rule**，修改捕获后缀、排除域名或 **Site Rule** 后通过 WebSocket 实时推送给扩展立即生效
- [ ] 修复排除域名匹配逻辑，正确支持通配符模式（如 `*.update.microsoft.com`、`*.example.com`）
- [ ] 扩展纯 JS 自动化测试覆盖通配符排除匹配、**Site Rule** 提取、清晰度菜单数据组装、DRM 状态展示与配置热更新处理
