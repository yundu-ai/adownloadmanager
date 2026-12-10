# 06: 流式低内存流媒体混流与 Live Recording 直播录制管线

**What to build:** 重构 `adm-media` 封装器为低内存流式落盘架构并修正容器与音轨映射缺陷，同时落地 **Live Recording** 直播录制能力，让用户能够持续录制无结束标记的 HLS 与动态 DASH 直播流，并在手动停止或触发安全上限时无损保存已录成品。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座, 03: Category 来源域名归类、记住上次目录与独立临时下载目录

**Status:** ready-for-agent

- [ ] 重构纯 Rust TS→MP4 与 fMP4 音视频合流为流式落盘读写，消除大体积视频整文件载入内存的峰值占用
- [ ] `RemuxBackend::Auto` 按输出目标扩展名准确分派封装容器（正确输出 `.mkv`/`.webm`/`.flv` 及 `.mp3`/`.ogg`/`.opus`/`.aac` 等常见音频容器），仅在确认音频为 ADTS AAC 时附加 `aac_adtstoasc` 滤镜，确保 TS 内嵌 MP3 音轨正常封装
- [ ] 实现 **Live Recording**：自动识别无 `#EXT-X-ENDLIST` 的 HLS 直播与 `type="dynamic"` 的动态 DASH 直播，进入 `Recording` 状态按清单节奏持续拉取增量 **Media Fragment** 并实时上报已录时长与体积
- [ ] 收到“停止录制”指令或触达可配置的时长/体积安全上限（默认 6 小时 / 20 GB，可调或关闭）时，立即将已录分片无损封装为 MP4/MKV 保存到本地；仅删除/取消操作才丢弃临时分片
- [ ] 通过本地模拟点播与直播 HLS/DASH 服务器集成测试验证流式封装、容器准确性、停止即保存与安全上限截断
