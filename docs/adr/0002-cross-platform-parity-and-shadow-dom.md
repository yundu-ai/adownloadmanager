# 三端 100% 功能对等与浏览器 Shadow DOM 悬浮条策略

ADM 目标在 Windows、macOS 与 Linux 三端实现 100% 功能对等，因此明确放弃 IDM 依赖的 Windows 内核 WFP 驱动（`idmwfp.sys`）、旧版 IE/XPCOM 兼容层以及 Win32 原生透明悬浮按钮（`idmbrbtn64.dll`）。所有浏览器捕获统一通过现代浏览器扩展（Manifest V3）完成，视频右上角的“下载该视频”悬浮条采用扩展内隔离的 Shadow DOM 组件渲染，本地 IPC 通道按平台抽象为 Windows Named Pipe 与 macOS/Linux Unix Domain Socket（并辅以本地 WebSocket）。

## Considered Options

- **Windows 优先 + Win32 原生悬浮窗 / WFP 驱动**：可覆盖无扩展的第三方桌面客户端且悬浮窗天然置顶，但驱动需要 EV 签名、跨平台不可移植，且多显示器/高 DPI 坐标同步极易错位。
- **仅在扩展 Popup 中展示嗅探结果**：开发最省事，但缺失 IDM 最核心的“播放页一键弹出下载条并选清晰度”交互体验。

## Consequences

- 所有系统集成能力（单实例锁、Native Messaging 注册、系统代理/PAC 读取、开机自启、系统托盘、关机/休眠、打开文件与目录）都必须通过统一跨平台抽象层同时提供 Windows、macOS、Linux 三端实现。
- 捕获边界明确止步于安装了扩展的现代浏览器（及手动粘贴/剪贴板/拖放/CLI/站点抓取），不拦截未装扩展的外部桌面软件 TCP 流量。
