# ADM Sidecar 插件模板（JSON-RPC 2.0 over stdio）

本模板展示如何基于 **JSON-RPC 2.0 over stdio（LSP 风格 `Content-Length` 分帧）** 编写 ADM 长时执行器插件，适用于封装外部原生工具（如 `yt-dlp`、`ffmpeg`、私有协议客户端）或需要流式进度上报与取消控制的 `transfer.executor` / `subtitle.provider` 场景。

## 目录结构

- `manifest.json`：遵循 `schema_version: 2`、`runtime: "sidecar"` 的插件清单，声明 `capabilities: ["transfer_executor"]`、`provides: ["transfer.executor"]` 与 `sidecar` 启动配置。
- `plugin.py`：零第三方依赖的 Python 3 Sidecar 服务实现，完整支持：
  - `initialize`：接收宿主下发的配置并返回插件能力声明。
  - `transfer/can_handle`：判断当前插件是否接管目标 URL。
  - `transfer/execute`：在独立工作线程中执行流式传输并持续推送 `$/progress` 通知。
  - `$/cancelRequest`：响应宿主取消信号（支持按请求 `id` 或 `task_id` 取消），返回 JSON-RPC `-32800` 错误码。
  - `shutdown`：取消活跃任务并优雅退出。

## 协议帧格式

所有 `stdin` / `stdout` 消息均采用与 LSP 一致的 HTTP 风格头部分帧：

```text
Content-Length: <UTF-8 字节数>\r\n
\r\n
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
```

> **重要约束**：`stdout` 必须严格只输出分帧后的 JSON-RPC 消息；任何调试日志必须写入 `stderr`，否则会破坏帧解析。

## 本地快速自测

无需依赖外部服务，可直接通过管道向 `plugin.py` 发送 `initialize` 和 `transfer/can_handle` 进行冒烟验证：

```bash
python3 - <<'PY' | python3 plugin.py
import json, sys

def frame(obj):
    raw = json.dumps(obj).encode("utf-8")
    return f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw

sys.stdout.buffer.write(frame({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}))
sys.stdout.buffer.write(frame({
    "jsonrpc": "2.0",
    "id": 2,
    "method": "transfer/can_handle",
    "params": {"url": "https://example.com/video/1", "host": "example.com"}
}))
sys.stdout.buffer.write(frame({"jsonrpc": "2.0", "id": 3, "method": "shutdown"}))
PY
```

## 离线校验与安装

```bash
cargo run -p adm-plugin -- validate .
```

将目录复制到 `<data_dir>/plugins/<plugin-id>/` 后，在 ADM Desktop 中完成敏感权限审批并点击 **重新加载插件** 即可启用。

## 扩展为其他语言 Sidecar

只要进程遵守相同的 `Content-Length` + JSON-RPC 2.0 协议，任何语言（Go、Rust、Node.js、C++、Python 等）均可作为 Sidecar 运行：只需修改 `manifest.json` 中的 `sidecar.command` 与 `sidecar.args`，并在 `sidecar.env_allowlist` 中按最小权限声明所需环境变量即可。
