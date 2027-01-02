# ADM 多语言插件开发包（Polyglot PDK）与 Component Model 指南

本文档面向 **C / C++ / Go / Rust / TypeScript / Sidecar** 开发者，提供基于 ADM 插件契约 **`adm:plugin@0.2.0`**（`wit/adm-plugin/v0.2/world.wit`）与 **`schema_version: 2`** 清单的端到端开发、编译、校验与调试参考。

---

## 1. 运行时选型矩阵

| 运行时 / 语言 | 适用场景 | 契约 / 协议 | 产物形态 | 推荐模板 |
| --- | --- | --- | --- | --- |
| **Declarative** | 纯 CSS/JSON/正则嗅探 | `manifest.json` `capture` | 纯 JSON | `assets/templates/declarative/` |
| **TypeScript / JS** | 90% 站点命名、过滤、URL 解析、请求头修补 | `adm.*` 宿主 API | `plugin.ts` / `plugin.js` | `assets/templates/ts/` |
| **Rust (Wasm)** | 高性能解析、复杂二进制/字幕处理 | WIT `adm:plugin@0.2.0` / `0.1.0` | `plugin.wasm` | `assets/templates/wasm-rust/` |
| **C (Wasm)** | 已有 C 算法库、极小体积组件 | WIT `adm:plugin@0.2.0` | `plugin.wasm` | `assets/templates/wasm-c/` |
| **C++20 (Wasm)** | 已有 C++ 媒体/协议库，RAII 封装 | WIT `adm:plugin@0.2.0` | `plugin.wasm` | `assets/templates/wasm-cpp/` |
| **Go (Wasm)** | Go 生态工具逻辑，编译为沙箱组件 | WIT `adm:plugin@0.2.0` | `plugin.wasm` | `assets/templates/wasm-go/` |
| **Sidecar** | 长时流式传输、封装 `yt-dlp`/`ffmpeg` 等原生 CLI | JSON-RPC 2.0 over stdio | 任意可执行文件/脚本 | `assets/templates/sidecar/` |

---

## 2. WIT 0.2 强类型契约概览 (`wit/adm-plugin/v0.2/world.wit`)

`adm:plugin@0.2.0` 相比 `0.1.0` 完成了两项核心升级：

1. **宿主能力按最小权限拆分为 8 个独立接口**：
   - `config`：`get-settings-json`、`get-string`、`get-secret`（读取 `x-adm-secret: true` 脱敏配置）
   - `log`：`emit(lvl, message)`（强类型 `level` 枚举）
   - `http`：`send(http-request)`（受 `permissions.network.domains` 门控与重定向复检）
   - `kv`：`get` / `set` / `delete` / `list-keys`（按插件 ID 隔离的配额 KV 存储）
   - `fs`：`read-text` / `write-text` / `read-bytes` / `write-bytes` / `exists`（受 `permissions.fs` 门控）
   - `process`：`run(exec-request)`（受 `permissions.process.programs` 白名单门控，禁止 shell 展开）
   - `progress`：`report(transfer-progress)`、`is-cancelled(task-id)`（仅导入到 `executor-plugin`）
   - `events`：`publish(event-message)`（受控事件总线）
2. **强类型领域结构 (`interface types`) + 可选扩展槽 (`extra-json`)**：
   - 覆盖 `capture-*`、`resolve-url-*`、`before-download-*`、`after-download-*`、`transfer-*`、`subtitle-*` 全部核心结构，无需在 C/C++/Go 中手写 JSON 编解码。
   - 每个顶层 record 均保留 `extra-json: option<string>` 作为前向兼容扩展槽。
3. **三个按职责隔离的 World**：
   - `world plugin`：导出 `hooks`（对应 `capture`、`resolve_url`、`download_hooks`）
   - `world executor-plugin`：导出 `transfer-executor` 并额外导入 `progress`（对应 `transfer_executor`）
   - `world subtitle-plugin`：导出 `subtitle-provider`（对应 `subtitle_provider`）

> `adm-daemon` 同时保留对 `adm:plugin@0.1.0` 的完整向后兼容；新插件建议在 `manifest.json` 中声明 `"schema_version": 2` 与 `"wit_version": "0.2.0"`。

---

## 3. 各语言编译为 WebAssembly Component Model 指南

ADM 要求所有 `runtime: "wasm"` 插件必须是 **WebAssembly Component Model 二进制**（魔数 `\0asm\x0d\x00\x01\x00`），核心模块（Core Wasm）会被 `validate` 与 `adm-daemon` 拒绝。

### 3.1 C（`wit-bindgen c` + `wasi-sdk`）

1. 安装 `wasi-sdk`（>= 25，含 `wasi-sdk-p2.cmake`）与 `wit-bindgen-cli`（`cargo install wit-bindgen-cli`）。
2. 复制模板 `plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-c/` 并执行：
   ```bash
   cmake -B build \
     -DCMAKE_TOOLCHAIN_FILE="$WASI_SDK_PATH/share/cmake/wasi-sdk-p2.cmake" \
     -DADM_WIT_DIR="/path/to/adownloadmanager/wit/adm-plugin/v0.2"
   cmake --build build
   ```
3. `CMakeLists.txt` 会调用 `wit-bindgen c` 生成 `plugin.h` / `plugin.c` / `plugin_component_type.o`，并以 `-mexec-model=reactor` 链接出可直接运行的 `plugin.wasm`。

### 3.2 C++20（`wit-bindgen c` + C++20 RAII + `wasi-sdk`）

1. 复制模板 `plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-cpp/`。
2. 构建命令与 C 模板完全一致：
   ```bash
   cmake -B build \
     -DCMAKE_TOOLCHAIN_FILE="$WASI_SDK_PATH/share/cmake/wasi-sdk-p2.cmake" \
     -DADM_WIT_DIR="/path/to/adownloadmanager/wit/adm-plugin/v0.2"
   cmake --build build
   ```
3. 模板默认开启 `-fno-exceptions -fno-rtti -Os`，并通过 `adm::OwnedWitString` 自动管理宿主分配的字符串内存。

### 3.3 Go（TinyGo `wasip2` + `wit-bindgen-go`）

1. 安装 Go >= 1.23 与 TinyGo >= 0.35。
2. 复制模板 `plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-go/`，将 `wit/adm-plugin/v0.2/world.wit` 放入 `./wit/world.wit`：
   ```bash
   go generate ./...
   go mod tidy
   tinygo build \
     -target=wasip2 \
     -buildmode=c-shared \
     --wit-package ./wit \
     --wit-world plugin \
     -opt=s -no-debug \
     -o plugin.wasm .
   ```

### 3.4 Rust（`wit-bindgen` + `wasm32-wasip2`）

```bash
rustup target add wasm32-wasip2
cargo build --target wasm32-wasip2 --release
cp target/wasm32-wasip2/release/<crate_lib_name>.wasm plugin.wasm
```

详见 `references/wit-component-guide.md`。

### 3.5 TypeScript / JavaScript

零外部构建工具链：直接编写单文件 `plugin.ts`（支持 `import type` 与 `export function`），由 `adm-daemon` 在加载时通过纯 Rust `oxc` 即时转译并在 `boa_engine` 沙箱中执行。

---

## 4. Sidecar 运行时开发指南（JSON-RPC 2.0 over stdio）

当插件需要执行长时 I/O、流式拉流或编排本地原生 CLI 时，使用 `runtime: "sidecar"`：

1. **清单配置**：
   ```json
   {
     "schema_version": 2,
     "runtime": "sidecar",
     "capabilities": ["transfer_executor"],
     "provides": ["transfer.executor"],
     "sidecar": {
       "command": "python3",
       "args": ["plugin.py"],
       "env_allowlist": ["HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY"]
     }
   }
   ```
2. **协议契约**：
   - 分帧：LSP 风格 `Content-Length: <bytes>\r\n\r\n<json>`。
   - 必需方法：`initialize`、`shutdown`、`transfer/can_handle`、`transfer/execute`（或 `subtitle/fetch`）。
   - 通知消息：插件向宿主发送 `$/progress`；宿主向插件发送 `$/cancelRequest`（含 `id` 或 `task_id`）。
   - 错误约定：取消时返回 JSON-RPC 错误码 `-32800`；日志仅允许写入 `stderr`。

---

## 5. 校验、检查与调试工作流

### 5.1 离线静态校验

```bash
# 校验 manifest.json（Draft 2020-12）、settings_schema、TS/JS 语法或 Wasm Component 结构
cargo run -p adm-plugin -- validate --strict <path/to/plugin-dir>
```

### 5.2 检查 Wasm Component 导出与导入（可选 `wasm-tools`）

```bash
# 验证 WIT 契约语法
wasm-tools component wit wit/adm-plugin/v0.2/world.wit

# 检查编译出的 plugin.wasm 导入/导出接口是否与 world 匹配
wasm-tools component wit plugin.wasm
```

### 5.3 常见排障清单

| 现象 | 常见原因 | 解决方案 |
| --- | --- | --- |
| `validate` 报错非 Component 二进制 | 编译成了 Core Wasm（`wasm32-unknown-unknown` 或 `wasip1`） | 切换到 `wasm32-wasip2`（`wasi-sdk-p2.cmake` / TinyGo `-target=wasip2`） |
| 加载时报错缺少导入函数 | 使用了环境 WASI I/O（如 `fopen`、`std::fs`、`net/http`） | 改用 `adm:plugin` 导出的 `fs`/`http`/`log`/`config` 接口 |
| 触发 `PendingApproval` 状态 | 第三方插件声明了 `network`/`fs`/`process` 权限 | 在 ADM Desktop -> 设置 -> 插件 中审批权限哈希 |
| Sidecar 帧解析失败 | 插件向 `stdout` 打印了调试日志 | 将所有日志重定向到 `stderr` |
| 打包超限被拒绝 | 打包时误包含了 `build/`、`target/` 或符号链接 | 分发前仅保留 `manifest.json`、入口产物与必要资源（<= 256 文件，<= 32 MiB） |
