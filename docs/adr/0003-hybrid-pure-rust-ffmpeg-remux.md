# 流媒体混流采用“纯 Rust 优先 + FFmpeg 无损兜底”混合策略

对于主流的 MPEG-TS（H.264 + AAC）和标准分片 MP4（fMP4），`adm-media` 优先使用内置的纯 Rust 混流器实现开箱即用、零外部依赖的无损封装；对于 H.265/HEVC、VP9、AV1、Opus、MKV、WebM、FLV 以及多音轨/外挂字幕等复杂场景，自动回退调用外部 FFmpeg（`-c copy` 无损流拷贝，不重编码）。

## Considered Options

- **100% 纯 Rust 零 FFmpeg**：彻底消灭外部二进制依赖，但从零编写并维护 HEVC/AV1/MKV/WebM/FLV/字幕封装器工作量极大，边缘兼容性风险高。
- **完全依赖 FFmpeg**：代码最简洁，但用户未安装 FFmpeg 时连最常见的 HLS/DASH MP4 视频都无法使用。

## Consequences

- 设置页与健康检查需要提供 FFmpeg 自动探测、自定义路径配置，以及缺失时的清晰提示（告知用户哪些基础格式仍可免 FFmpeg 直接下载，哪些高级格式需要 FFmpeg）。
