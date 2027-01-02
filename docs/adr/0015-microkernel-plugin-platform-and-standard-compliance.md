# ADR-0015: 微内核插件平台解耦、三轨运行时与行业标准合规体系

## Context

`ADR-0012` 确立了「浏览器纯声明式 Capture Rule + `adm-daemon` 沙箱（JS/TS + Wasmtime WIT）」的双侧混合插件架构。随着社区与多语言插件生态的演进，当前实现暴露出四个结构性限制：

1. **核心调度与具体站点/外部工具耦合**：`adm-daemon` 中的 `ytdlp_worker.rs` 硬编码了 13+ 个视频站点的 URL 路由与 `yt-dlp` 调用，`subtitles/fallback.rs` 硬编码了 `bilibili-cli`、`yt-dlp` 与 `downsub.com`。这违背了“插件即插件、内核零站点知识”的微内核原则。
2. **扩展点无法表达长时流式执行器**：现有 `adm:plugin@0.1.0` 仅覆盖短时同步钩子（`capture_enrich`、`resolve_url`、`before_download`、`after_download`），缺少面向流式进度上报与取消信号的 `transfer.executor` 与 `subtitle.provider` 扩展点。
3. **跨语言 ABI 与多语言 PDK 不足**：`0.1.0` WIT 依赖裸 JSON 字符串传参，对 C/C++/Go/Zig 开发者门槛较高；CLI 仅内置 Rust Wasm 模板，缺少 C/C++/Go/Sidecar 工具链支持与本地回放测试能力。
4. **生命周期、依赖与供应链治理空白**：缺乏 OSGi 风格的生命周期状态机与 SemVer 依赖解析、隔离 KV 存储与敏感配置脱敏、插件间受控通信，以及面向分发的 `.admpkg`、SPDX SBOM、TUF 元数据校验、SLSA Provenance 验证与 OpenAPI 3.1 Registry 契约。

## Decision

我们将 ADM 插件平台演进为「**微内核 + 三轨运行时 + 行业标准合规体系**」：

1. **微内核解耦（扩展点优先于硬编码）**：
   - 新增 `transfer.executor` 与 `subtitle.provider` 标准扩展点，支持匹配探测、流式进度回调与取消令牌。
   - `adm-daemon` 删除硬编码站点列表（`is_ytdlp_page_url`、`is_bilibili_url` 等），改为向 `PluginRegistry` 按优先级路由到已激活的 `transfer.executor` / `subtitle.provider` 插件。
   - `yt-dlp` 与多平台字幕提取器迁出为独立的官方插件（`official.ytdlp-executor`、`official.subtitle-providers`），可独立启用、禁用、替换或升级。

2. **三轨沙箱/隔离运行时（统一契约）**：
   - **JS/TS 沙箱**（`oxc` + `boa_engine`）：零构建门槛脚本插件。
   - **WebAssembly Component Model 沙箱**（`wasmtime` + WASI Preview 2 + WIT）：跨语言（Rust / C / C++ / Go / Zig 等）进程内编译型插件，强制启用 `fuel`、`epoch_interruption` 与 `StoreLimits` 内存上限。
   - **JSON-RPC 2.0 over stdio Sidecar 运行时**（借鉴 LSP framing、`$/progress`、`$/cancelRequest`）：面向长时 I/O、原生二进制封装（如 `yt-dlp`）及外部进程插件，具备受限环境变量白名单、工作目录隔离、超时与取消强杀保护。

3. **WIT 0.2 强类型演进与双版本兼容**：
   - 发布 `wit/adm-plugin/v0.2/world.wit`（`package adm:plugin@0.2.0`），拆分 `adm:host/*` 能力接口并引入强类型 record，同时保留 `adm:plugin@0.1.0` 完整向后兼容。

4. **OSGi 风格生命周期、依赖解析、安全存储与受控通信**：
   - 清单升级支持 `schema_version: 2`（向下兼容 v1），增加 SPDX `license`、`engines.adm`（SemVer 范围）、`provides`、`dependencies`、`optional_dependencies`、`requires_tools`、`integrity`。
   - 引入 `Installed` / `Resolved` / `PendingApproval` / `Starting` / `Active` / `Stopping` / `Disabled` / `Faulted` 生命周期模型与 SemVer 依赖拓扑解析（检测缺失依赖、版本冲突与循环依赖）。
   - 提供插件隔离 KV 存储（带配额上限）、敏感配置（`x-adm-secret: true`）脱敏存储，以及受控的 Service Lookup 与 Typed Event Bus。

5. **供应链安全、打包分发与生态治理**：
   - 定义确定性 `.admpkg` 打包格式与自动生成的 `sbom.spdx.json`。
   - 内置 TUF 元数据验证器（防回滚、过期检查、目标摘要校验）与 SLSA Provenance 结构验证器，配套 OpenAPI 3.1 Registry 规范与分级信任治理文档。
   - 扩展 `adm-plugin` CLI 为全生命周期工具（`init` / `build` / `test` / `validate` / `pack` / `verify`），内置 TS、JS、Rust、C、C++、Go、Sidecar 模板。

## Consequences

- `adm-daemon` 成为纯粹的下载与调度微内核，不再随站点变化或第三方工具变更而修改核心代码。
- C/C++、Go、Rust、TS/JS 开发者均可通过统一 CLI 脚手架与合规测试套件构建、验证和打包插件。
- 现有 `schema_version: 1` 清单与 `adm:plugin@0.1.0` Wasm 插件保持 100% 向后兼容，平滑过渡。
