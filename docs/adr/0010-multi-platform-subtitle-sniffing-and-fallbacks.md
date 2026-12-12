# 多平台字幕采用浏览器主世界三层嗅探与两级兜底架构

主流视频平台的字幕分发方式高度异构（HTML `<track>`、独立 `.vtt`/`.srt`/`.ass`/`.ttml` 网络请求、HLS/DASH 清单内嵌轨、YouTube 带 `pot` 签名与 `&tlang=` 自动翻译参数的 `/api/timedtext`、以及 B 站带 WBI 签名与登录态的 `player/wbi/v2` BCC JSON），而外部网页工具 `downsub.com` 全站受 Cloudflare Managed Challenge 保护，直接后台 HTTP 请求会返回 `403`。因此我们采用「浏览器优先的三层嗅探 + 声明式 **Site Rule** 扩展 + 两级兜底」架构：在扩展侧结合可热更新的 **Site Rule** 新增字幕字段与极薄的平台协议处理器（YouTube `captionTracks`/`tlang`/`pot` 关联与 B 站 BCC 响应解析），在 `adm-media` 中提供纯 Rust 字幕归一化与双语合并转换器；当主链路无法直接获取可用字幕（如缺少实时 `pot` 令牌、非浏览器粘贴链接或受限平台）时，依次降级为可选本地 CLI（`bilibili-cli` / `yt-dlp`）静默拉取，最终兜底在用户默认浏览器中打开 `https://downsub.com/?url=...` 并由扩展的短时定向接管会话自动拦截字幕文件回流至 `adm-daemon`。

## Considered Options

- **由 `adm-daemon` 后台直接抓取 `downsub.com` 或内嵌隐藏 WebView 自动过盾点击**：全站受 Cloudflare 质询拦截，既不可靠又引入沉重浏览器内核，违背 ADR-0008 的边界原则。
- **跳过浏览器端嗅探，全部视频页统一调用 `yt-dlp` / `bilibili-cli` 后台探测字幕**：增加外部进程冷启动延迟，并需要重复提取或维护浏览器登录态，无法在悬浮下载条中即时响应。
- **在浏览器扩展中按域名全量硬编码 YouTube / B 站提取规则**：站方调整接口路径或字段命名后必须重新打包并过审扩展，违背 ADR-0006 确立的热更新原则。

## Consequences

- 浏览器主世界旁路直接复用用户实时登录态、WBI 签名与 YouTube `pot` 参数，并支持在仅检测到 **Subtitle Track** 或视频受 DRM 保护的页面独立展示悬浮条字幕下载入口。
- 字幕被提升为与音视频并列的一等资源模型，既支持多语言独立下载为 **Download Task**，也支持随视频联动输出同名侧车文件或无损 FFmpeg 软封装，并保持默认输出格式可配置（默认 `.srt`，保留 `.ass`/`.ssa` 原始样式）。
- DownSub 定向接管会话按标签页与短时效（15 分钟）精确匹配 `.srt`/`.vtt`/`.txt` 下载并自动规整文件名，避免把普通文本或字幕后缀强行加入全局默认捕获清单而干扰日常浏览。
