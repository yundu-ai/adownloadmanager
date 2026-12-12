# 05: 字幕两级兜底（本地 CLI 静默补位与 DownSub 定向接管闭环）

**What to build:** 补齐主链路无法直连获取字幕以及用户直接在桌面端粘贴视频链接场景的完整闭环：当 YouTube `timedtext` 返回空响应/403/429、B 站接口受阻或非浏览器入口请求字幕时，自动依次回退至可选本地 CLI（`bilibili-cli` / `yt-dlp`）静默拉取，并在最终兜底层提供一键跳转 DownSub 并由浏览器扩展定向接管回流 ADM 的体验。

**Blocked by:** 01: 纯 Rust 字幕归一化、双语合并引擎与字幕下载管线底座, 03: 悬浮下载条与 Popup 字幕升级（纯字幕 / DRM 模式、三组语言分区与多选双语）, 04: 参数化外部 CLI 运行器与原生二进制工具托管底座

**Status:** ready-for-agent

- [ ] 当直连下载 **Subtitle Track** 遇到空响应、HTTP 403/429 或用户通过 `adm-ipc` 直接提交视频页面 URL 请求字幕时，若设置允许本地 CLI 兜底且工具可用，`adm-daemon` 自动按站点路由调用 `bilibili-cli`（B 站）或 `yt-dlp`（YouTube 含自动翻译语种及其他通用站点）提取字幕，并将结果送入纯 Rust 归一化与双语合并管线
- [ ] 当两级中第一级 CLI 不可用或执行失败时，守护进程向扩展与桌面端返回结构化降级信号与预构造的 `https://downsub.com/?url=<URL编码视频链接>` 兜底入口
- [ ] 悬浮条、Popup 与 `adm-ipc` 提供「通过 DownSub 下载字幕」一键动作：在默认浏览器打开目标 DownSub 页面，同时在扩展 `chrome.storage.session` 中创建 15 分钟有效期的定向接管会话（记录来源 Tab、原视频标题与目标保存目录）
- [ ] 扩展在定向接管会话有效期内精准拦截该 DownSub 标签页触发的 `.srt`/`.vtt`/`.txt` 浏览器下载，套用原视频标题与目标目录转交 `adm-daemon` 保存；超时或非目标标签页下载完全放行，保持全局 `default_capture_extensions` 洁净不受影响
- [ ] 守护进程集成测试（Fake CLI 运行器 + 模拟 403/空体字幕服务）与扩展 Node 测试端到端验证直连失败切 CLI、CLI 失败降级 DownSub 提示、定向接管命中重命名以及 15 分钟过期失效
