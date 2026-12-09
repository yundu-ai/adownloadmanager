# 统一采用本地 WebSocket JSON 协议作为全端 IPC 接口

`adm-daemon` 对外统一提供本地回环 WebSocket（`ws://127.0.0.1:<port>`，强制本地随机 Token 鉴权与 Origin 校验）作为浏览器扩展、当前 `egui` 桌面端以及未来 Tauri v2 前端的唯一标准双向通信协议；跨平台本地 Socket（Windows Named Pipe / macOS 与 Linux Unix Domain Socket）仅保留给 Native Messaging Host 的“守护进程自动拉起”与 CLI 命令使用。

## Considered Options

- **桌面端全走本地 Pipe / Unix Socket，未来 Tauri v2 走 `invoke` 中转**：可避开本地回环端口管理，但需要维护两套完全不同的客户端传输封装，且未来接入 Tauri v2 时必须额外编写一层 Rust Command 转发胶水代码。

## Consequences

- 浏览器扩展、现有 `egui` 客户端与未来的 Tauri v2（React/Vue）前端共享完全一致的 JSON 请求/响应和实时事件推送契约，替换 UI 壳几乎零后端改造成本。
- 必须在服务端严格执行回环地址绑定、随机高熵 Token 校验与受信任 Origin 过滤，防止任意网页通过本地端口发起 CSRF 攻击。
