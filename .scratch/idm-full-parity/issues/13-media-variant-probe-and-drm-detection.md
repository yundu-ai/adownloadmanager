# 13: Media Variant（清晰度/音轨/字幕）探测选择与 DRM 识别

**What to build:** 打破当前强制自动下载最高码率的限制，为 **Media Stream** 建立“先探测、后选轨”两阶段交互：输入或嗅探到 `.m3u8`/`.mpd` 时先解析返回所有可选 **Media Variant**（视频分辨率、帧率、码率、编码、独立音轨、字幕轨及预估体积）和 `is_drm_protected` 标记，供用户在确认弹窗勾选所需组合（或开启“默认直接选最高画质跳过选择”），并在遇到 Widevine/FairPlay/PlayReady DRM 保护流时明确提示无法下载。

**Blocked by:** 12: Media Fragment 逐片落盘断点续传与 DASH SegmentBase 支持

**Status:** ready-for-agent

- [ ] `adm-ipc` 新增流媒体探测请求与响应，返回协议类型、建议标题、全部可选 **Media Variant**（视频轨、独立音轨、字幕轨、编码、预估大小）及 `is_drm_protected` 状态
- [ ] 桌面端新建流媒体与捕获流媒体时弹出清晰度/音轨/字幕选择器，支持用户自由组合（例如 1080p 视频 + 指定语言音轨 + 字幕，或仅下载音频）
- [ ] 设置中提供“默认自动选最高画质跳过选择”开关
- [ ] 遇到 HLS/DASH DRM 保护标记（如 `SAMPLE-AES`/`ContentProtection` 指向 Widevine/FairPlay/PlayReady）时准确标记并清晰提示受 DRM 保护无法下载，绝不尝试破解
- [ ] 集成测试验证多码率 HLS/DASH 探测返回完整 **Media Variant**、按用户选定变体精确拉流混流，以及 DRM 清单被准确识别拒绝
