# 12: Media Fragment 逐片落盘断点续传与 DASH SegmentBase 支持

**What to build:** 彻底重构 **Media Stream** 下载流水线，消除大视频全量缓存在内存导致的内存溢出与暂停重下问题：每个流媒体任务将 **Media Fragment** 逐片写入持久化临时目录并记录完成索引，暂停或崩溃重启后仅补下缺失切片；同时补齐 DASH `SegmentBase`（单文件字节区间索引）解析，并将流媒体拉流完整接入双层 **Speed Limiter** 与“纯 Rust 优先 + FFmpeg `-c copy` 兜底”无损混流。

**Blocked by:** 02: Category 独立归档目录、.admpart 临时写入与同名冲突策略, 03: 真实双层 Speed Limiter（全局共享总带宽 + 单任务独立限速）

**Status:** ready-for-agent

- [ ] HLS 与 DASH 下载过程中每个 **Media Fragment**（及 AES-128 解密后数据）直接按序落盘至任务临时目录，不再在内存中累积整部视频
- [ ] 任务暂停、进程崩溃或重启后恢复下载时，依据持久化切片索引跳过已落盘的 **Media Fragment**，仅请求未完成切片
- [ ] DASH 解析补齐 `SegmentBase`（初始化区间 + 媒体字节区间）及独立音视频/字幕轨识别
- [ ] 全部切片完成后执行无损混流（纯 Rust 优先处理 TS H.264+AAC 与标准 fMP4，HEVC/VP9/AV1/MKV/WebM/FLV/多字幕自动回退 FFmpeg `-c copy`），经 `.admpart` 原子落盘并清理临时切片目录
- [ ] 本地模拟媒体服务器集成测试验证中断续传不会重复拉取已完成切片、DASH `SegmentBase` 完整下载以及输出视频文件完整性
