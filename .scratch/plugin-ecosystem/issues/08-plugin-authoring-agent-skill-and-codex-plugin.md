# 08: 符合 agentskills.io 的 adm-plugin-authoring Skill、脚手架校验脚本与 Codex Plugin 包装

**What to build:** 为社区开发者与 AI 编程助手打造开箱即用的标准插件开发 Skill 与仓库级 Codex Plugin 包装。用户在克隆本仓库或接入任意遵循 `https://agentskills.io/specification` 或 Codex Plugin 规范的 AI 工具后，只需提出类似「帮我写一个 B 站/YouTube/小红书插件」的请求，AI 即可触发该 Skill、查阅与宿主代码单一事实来源对齐的 WIT 契约与 Draft 2020-12 Schema 参考、调用自带脚手架快速生成 JS 或 Rust-WIT 插件骨架、并通过离线规范校验脚本确保产出的插件包直接放入 ADM 插件目录即可通过加载并正常工作。

**Blocked by:** 04: 官方内置抖音插件（builtin.douyin）与端到端智能命名闭环, 05: WebAssembly Component Model（WIT）标准运行时（wasmtime）与双轨等价验证, 06: 全生命周期任务钩子（on_resolve_url / before_download / after_download）与敏感权限网关

**Status:** ready-for-agent

- [ ] 在仓库标准 Skill 路径创建严格符合 `https://agentskills.io/specification` 的 `adm-plugin-authoring` Skill，包含简洁聚焦且高触发精度的 `SKILL.md`（清晰涵盖纯声明式、JS 与 Wasm WIT 三条选型路径、最小权限原则与端到端校验闭环）
- [ ] 在 Skill 的 `references/` 目录中沉淀与仓库实际实现保持一致的权威参考文档：Draft 2020-12 清单/配置/Hook 契约指南、**Capture Rule** 编写规范、WebAssembly Component Model（WIT）接口详解及官方抖音插件拆解范本
- [ ] 在 Skill 的 `scripts/` 与 `assets/` 中提供可执行的插件目录初始化脚手架脚本、基于仓库同一套 Draft 2020-12 Schema 的离线插件包校验脚本，以及可即改即用的 JS 插件模板与 Rust-WIT Wasm Component 最小模板
- [ ] 同步在仓库创建符合 Codex Plugin 规范的插件包装目录（含有效清单文件）与仓库级插件市场索引，使遵循 Agent Skills 与 Codex Plugin 两类生态的 AI 工具均可自动发现
- [ ] 运行标准 Skill 规范校验脚本确认 `adm-plugin-authoring` 元数据与目录结构 100% 合规，并执行自动化验证：调用脚手架分别生成示例插件包 -> 通过离线校验脚本 -> 被真实 `adm-plugin` 宿主成功加载并执行核心钩子
