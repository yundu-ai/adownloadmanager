# 06: 全生命周期任务钩子（on_resolve_url / before_download / after_download）与敏感权限网关

**What to build:** 将插件平台从浏览器捕获阶段贯通至完整的下载任务生命周期，并在 JS 与 Wasm 双轨运行时上统一落地最小权限与敏感能力网关。用户可以直接在桌面端粘贴链接触发经授权插件的 `on_resolve_url` 解析资源，下载启动前允许插件经 `before_download` 动态修正请求头或最终文件名，下载完成后异步触发 `after_download` 执行自定义整理与元数据归档；所有网络、受限文件与外部工具访问均受显式白名单审批与运行期网关强制拦截，并清晰守护预留的 `publish` 与 `ui` 扩展位。

**Blocked by:** 02: JavaScript 沙箱运行时（boa_engine）、多插件优先级管线与 on_capture_enrich 实时富化, 05: WebAssembly Component Model（WIT）标准运行时（wasmtime）与双轨等价验证

**Status:** ready-for-agent

- [ ] 在 JS（`boa_engine`）与 Wasm（`wasmtime` WIT）双轨运行时中统一打通 `on_resolve_url`、`before_download` 与 `after_download` 三个任务生命周期钩子，且沿用同一套确定性优先级管线、契约 Schema 校验与独立超时/燃料熔断
- [ ] 实现运行期敏感能力网关：未获用户批准敏感权限的插件处于待授权态无法执行；已批准插件调用 `network` 宿主桥时严格校验请求目标域名命中清单白名单（遵循代理/重定向二次域名校验防 SSRF 绕过），`fs` 仅允许访问下载成品相关路径与插件专属数据目录并禁止路径穿越，`process` 仅允许调用声明白名单内的无 Shell 参数化外部工具；严禁插件读取 **Site Login** 或 **Publish Account** 的凭据目录
- [ ] `on_resolve_url` 接入桌面端/IPC 直链解析入口，能够将页面 URL 解析为可下载资源、请求头与推荐文件名并进入标准 **Download Offer** / **Download Task** 流程
- [ ] `before_download` 在任务实际发起传输前按序应用插件返回的请求头补丁与文件名修正；`after_download` 在 **Download Task** 落盘进入 `Completed` 后异步调度执行，后处理抛错或超时仅记录插件诊断而不影响已完成任务状态
- [ ] 清单能力宣言与运行期守卫完整识别并保留 `publish`（外部 **Publish Adapter**）与 `ui`（独立沙箱 WebView 面板）扩展位，对尚未开放的扩展点调用返回明确、可诊断的阶段提示而非静默失效
- [ ] 在隔离守护进程 + 本地模拟 HTTP 服务器集成测试接缝下，分别使用 JS 与 Wasm 插件端到端验证三个生命周期钩子、白名单放行与越权域名/路径拦截、权限变更触发重新审批及后处理失败隔离
