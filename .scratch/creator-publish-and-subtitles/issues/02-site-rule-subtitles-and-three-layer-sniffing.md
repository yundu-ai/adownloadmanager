# 02: 声明式 Site Rule 字幕扩展与通用 / B 站 / YouTube 三层嗅探

**What to build:** 升级可热更新的声明式 **Site Rule** 与浏览器扩展媒体嗅探管线，使浏览通用视频站、B 站（含多 P 切换）与 YouTube（含人工字幕、ASR 自动字幕及 130+ 语种自动翻译）时，扩展能实时捕获并结构化汇总当前页的全部 **Subtitle Track**，并与既有 HLS/DASH 内嵌字幕统一去重同步。

**Blocked by:** 01: 纯 Rust 字幕归一化、双语合并引擎与字幕下载管线底座

**Status:** ready-for-agent

- [ ] `SiteRule` 协议与持久化向后兼容扩展可选字幕字段（`subtitle_url_patterns`、`subtitle_json_paths`、`subtitle_regexes`、`subtitle_protocol`），内置 YouTube 与 B 站默认声明式字幕规则并通过既有 `ConfigUpdated` 机制热同步至浏览器扩展（遵循 ADR-0006）
- [ ] 浏览器扩展实现通用字幕嗅探层：采集页面 `<video>`/`<audio>` 下的 `<track kind="subtitles|captions">` 元素，旁路捕获 `.vtt`/`.srt`/`.ass`/`.ssa`/`.ttml`/`.dfxp` 与 `text/vtt`、`application/ttml+xml` 网络请求，并与 HLS/DASH 清单探测到的字幕轨合并去重
- [ ] 浏览器扩展实现 YouTube 专项层：按热更新规则解析页面主世界 `ytInitialPlayerResponse` 与 `/youtubei/v1/player` 中的 `playerCaptionsTracklistRenderer`，准确区分人工字幕、ASR 自动字幕并提取 `translationLanguages` 全量目标语种；同步旁路记录播放器真实发出的 `/api/timedtext` 请求参数（保留 `pot` 与会话签名），供下载自动翻译字幕时动态拼装 `&tlang=<lang>&fmt=json3|vtt`
- [ ] 浏览器扩展实现 B 站专项层：按热更新规则旁路捕获播放器携带 WBI 签名与实时登录态的 `player/wbi/v2` 响应，提取当前分 P 全部 CC 与 AI 字幕轨元数据及 `subtitle_url`，并在分 P 切换时自动刷新当前标签页字幕列表
- [ ] 扩展通过统一 IPC 消息将页内捕获的 **Subtitle Track** 列表及来源请求上下文（URL、Referer、Cookie、标题）同步给悬浮面板、Popup 与 `adm-daemon`
- [ ] 扩展纯 JS Node 自动化测试覆盖规则热更新解析、三层字幕提取去重、YouTube `pot`/`tlang` URL 构造以及 B 站多 P 切换刷新行为
