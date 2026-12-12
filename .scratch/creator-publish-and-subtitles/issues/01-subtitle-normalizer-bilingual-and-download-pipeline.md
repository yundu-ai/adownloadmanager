# 01: 纯 Rust 字幕归一化、双语合并引擎与字幕下载管线底座

**What to build:** 在后台引擎与守护进程中将 **Subtitle Track** 提升为一等可下载资源：用户提交 1 条或多条字幕下载请求（独立下载或随视频 **Download Task** 联动）时，系统自动把主流平台异构原始字幕无损规整为标准 `.srt`/`.vtt`（支持保留原始格式及 `.ass`/`.ssa` 特效样式），支持双语时间轴对齐合并，并按标准命名输出独立文件、同名侧车文件或 FFmpeg 无损软封装字幕。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] `adm-media` 纯 Rust 字幕归一化器支持解析并转换 B 站 BCC JSON、YouTube `json3`、YouTube 滚动重叠 `vtt`（自动按时间窗与文本前缀去重合并）、TTML/DFXP、WebVTT 与 SRT，按用户设置输出标准 `.srt`（默认）、`.vtt` 或保留原始格式，对 `.ass`/`.ssa` 特效字幕默认原样透传不丢失样式
- [ ] 支持双语对照合并模式：当用户勾选 2 条不同语言 **Subtitle Track** 并开启双语合并时，按时间重叠区间对齐生成上下双行字幕文件（`<主文件名>.<语言1>-<语言2>.<扩展名>`）
- [ ] `adm-store` 顺序迁移与 `adm-ipc` 契约扩展完成：持久化全局字幕偏好设置（默认输出格式、常用自动翻译语种默认 `zh-Hans`/`zh-Hant`/`en`/`ja`/`ko`、默认双语合并开关、是否启用本地 CLI 兜底）以及视频 **Download Task** 的多字幕联动附件配置（`sidecar` | `soft_embed`）
- [ ] `adm-daemon` 支持将单条或多条 **Subtitle Track** 单独创建为独立 **Download Task**（命名为 `<规整视频标题>.<语言码>.<扩展名>`），并支持在视频下载完成后自动产出同名侧车字幕（`<视频主文件名>.<语言码>.<扩展名>`）或经 FFmpeg 无损软封装进容器（遵循 ADR-0003，无重编码）
- [ ] `adm-media` 与 `adm-daemon`（本地模拟 HTTP 服务器 + WebSocket IPC）黑盒集成测试覆盖全部原始格式样本、滚动行去重、双语对齐、侧车命名、FFmpeg 软封装及设置持久化重启恢复
