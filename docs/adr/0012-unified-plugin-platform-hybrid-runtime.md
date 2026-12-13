# 统一插件平台采用双侧混合架构、双轨沙箱运行时与标准规范契约

为支持用户围绕下载捕获、命名与资源解析、下载后处理、**Publish Adapter** 及桌面端配置面板共建生态，同时严守浏览器 Manifest V3 CSP 禁止动态执行脚本的安全约束与 ADR-0006 确立的热更新与拒绝 DRM 绕过原则，我们将 **Site Rule** 向上兼容收敛进统一的 **Plugin** 平台，采用「浏览器纯声明式 **Capture Rule** + `adm-daemon` 沙箱双轨执行」的混合架构。

每个目录式 **Plugin** 包由元数据清单、面向扩展的纯声明式 **Capture Rule**（支持活跃媒体容器作用域与多源字段采集降级链）以及运行在 `adm-daemon` 沙箱内的可选可编程逻辑组成：零门槛脚本插件同时支持 JavaScript（`js`）与 TypeScript（`ts`，加载期经纯 Rust **Oxc** 编译器完成解析与类型擦除后缓存）并运行在复用的纯 Rust JS 引擎 `boa_engine` 中，高性能与多语言编译插件严格遵循 WebAssembly Component Model（WIT）规范并运行在精简裁剪的 `wasmtime` 引擎中；两类运行时共享一致的最小默认权限模型、敏感能力白名单审批（`network` / `fs` / `process` / `publish`）与指令步数/燃料及时间熔断保护。所有清单结构、动态配置表单（驱动 Dioxus 0.7 桌面端渲染）与跨边界契约统一采用 **JSON Schema Draft 2020-12** 作为单一事实来源，并配套符合 `agentskills.io` 规范的仓库级开发 Skill 降低社区与 AI 编写插件的门槛。

## Considered Options

- **纯声明式 JSON/DSL 扩展规则（沿用旧 Site Rule 形态扩充模板语法）**：零沙箱复杂度，但无法承载条件清洗、自定义流筛选配对、网络接口解析、下载后处理及未来发布与 UI 扩展等全生命周期可编程场景。
- **扩展侧动态注入用户脚本（如 `chrome.userScripts`）**：可直接操作网页 DOM，但强依赖用户开启浏览器开发者模式，违背标准扩展商店分发与 MV3 安全边界。
- **纯 `adm-daemon` 后台拉取解析**：无需扩展采集字段，但面对抖音推荐流/`modal_id` 等强依赖登录态与前端实时状态的 SPA 页面极易丢失当前播放上下文或触发风控。
- **Wasm 侧采用 `wasmi` + 自定义线性内存 JSON ABI**：二进制体积更轻，但 `wasmi` 尚不支持 WebAssembly Component Model / WIT 行业标准，不利于多语言标准工具链与 AI 自动生成强类型绑定。

## Consequences

- `ADR-0006` 继续作为「声明式采集原则与明确拒绝 DRM 绕过」的合规基线保留；历史 **Site Rule** 导入入口与数据结构作为纯配置 **Capture Rule** 形态平滑兼容，内置第一方站点逻辑将从核心代码按范式渐进迁出为内置 **Plugin**（首期由抖音内置插件落地验证）。
- 双源目录加载（内置插件 + `<data_dir>/plugins/<plugin-id>/` 同 ID 覆盖）原生兼容 ADM 便携模式与本地开发热重载；零敏感权限插件开箱即用，声明敏感权限的第三方插件首次加载保持待授权态直至用户在桌面端设置中心明确批准。
- 引入 `wasmtime`（最小特性集 `runtime` + `cranelift` + `component-model`）与纯离线 `jsonschema`（Draft 2020-12）会略微增加 `adm-daemon` 编译耗时与体积，换取标准 WIT 生态兼容性、燃料级隔离与三层统一契约校验。
- 桌面端 UI 扩展首期通过 Draft 2020-12 `settings_schema` 原生渲染以保持与 Dioxus 0.7 视觉和主题一致，复杂自定义视图预留为后续独立沙箱 WebView 面板扩展位。
