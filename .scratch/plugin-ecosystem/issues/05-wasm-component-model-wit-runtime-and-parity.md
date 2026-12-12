# 05: WebAssembly Component Model（WIT）标准运行时（wasmtime）与双轨等价验证

**What to build:** 让社区开发者能够使用 Rust、Go 等任意支持 WebAssembly Component Model（WIT）标准的语言编写高性能、强隔离的 `.wasm` 插件，并在 `adm-daemon` 中与 JavaScript 插件享有完全等价的调度管线、配置访问、错误隔离与资源熔断保护。本工单确立仓库权威 WIT 接口契约，集成精简裁剪的 `wasmtime` 运行时并配套真实编译的最小 Wasm Component 示例插件，验证 JS 与 Wasm 插件在同一优先级管线中无缝混排协作。

**Blocked by:** 02: JavaScript 沙箱运行时（boa_engine）、多插件优先级管线与 on_capture_enrich 实时富化

**Status:** ready-for-agent

- [ ] 在仓库中确立权威、版本化的 WebAssembly Component Model WIT 世界与接口定义，覆盖宿主导入能力（读取配置、受控日志与受权限校验的能力桥）与插件导出的核心生命周期钩子，其语义与 Draft 2020-12 Hook 契约完全对齐
- [ ] 在 `adm-plugin` 中接入精简特性裁剪的 `wasmtime` 引擎（启用 `component-model`、`cranelift` 与燃料/超时中断），支持加载目录式插件包中的 `.wasm` Component 产物并执行 `on_capture_enrich`
- [ ] 为 Wasm Component 执行配置严格 `fuel` 指令预算与墙钟超时熔断机制；陷入死循环、陷阱（trap）或返回非法契约的 Wasm 插件会被可靠隔离跳过并记录清晰诊断信息
- [ ] 提供一份真实的最小 Wasm Component 示例插件（附带可复现构建方式），并在隔离守护进程集成测试接缝下端到端验证：Wasm 插件独立执行富化命名、JS 插件与 Wasm 插件按优先级混排协作、以及耗尽 `fuel` 的恶意/缺陷 Wasm 插件被安全熔断降级
