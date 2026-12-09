# 16: Firefox MV3 适配、右键批量抓链与跨平台修饰热键

**What to build:** 让浏览器捕获在主流浏览器与三端操作习惯上完全补齐：共用扩展核心代码同时产出 Chromium MV3（Chrome/Edge/Brave）与 Firefox MV3 两套可加载构建包；补齐右键“下载选中区域的所有链接”与“下载此页面全部链接（弹出过滤勾选页批量入队）”；实现三端一致的 `Alt`/`Option` 临时屏蔽与可自定义强制接管热键（默认 `Alt+Shift` / `Option+Shift`）。

**Blocked by:** 14: 浏览器扩展升级：通用嗅探、Shadow DOM 视频悬浮条与 JSON Site Rule 热更新

**Status:** ready-for-agent

- [ ] 扩展工程支持同时产出 Chromium MV3 与 Firefox MV3 清单版本，双浏览器下的下载拦截、Cookie 采集、双通道通信与视频悬浮条行为一致
- [ ] 浏览器右键菜单新增“使用 ADM 下载选中区域的链接”与“使用 ADM 下载此页面全部链接”，打开批量链接过滤勾选页（按扩展名/关键词/类型筛选、勾选并指定目标 **Queue** 一键批量提交）
- [ ] 支持页内按住 `Alt`（macOS 为 `Option`）临时屏蔽接管，按住用户可自定义的强制接管组合键（默认 `Alt+Shift` / `Option+Shift`）强制交由 ADM 下载
- [ ] 扩展纯 JS 自动化测试覆盖选中区/全页链接提取去重、后缀与关键词过滤、热键状态判定以及批量提交协议消息构建
