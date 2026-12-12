# Spec: 统一插件平台、抖音官方示例插件与 AI 插件开发 Skill

Status: ready-for-agent

## Problem Statement

随着用户使用 ADM 捕获和整理来自抖音、B 站、YouTube 等不同内容平台的音视频与字幕资源，当前系统存在三个显著痛点：

1. **站点特定命名与解析逻辑僵化，且无法由社区扩展**：目前浏览器扩展提取页面标题仅支持单个 CSS 选择器或直接回退页面 `<title>` / `og:title`。面对抖音这类现代 SPA 站点（单视频详情页、推荐流多卡片并存与 `modal_id` 弹窗），页面标题往往只是站名或残缺文本，用户希望以「视频作者 + 视频简介」自动生成可读文件名，并自由配置清洗规则（如是否去掉 `#话题`、长度上限与缺失降级策略）。更广泛地，不同站点在元数据提取、流筛选配对、请求头修正、直链解析、下载后处理乃至平台发布上的差异高度多样，但现有的 **Site Rule** 仅支持极有限的声明式字段，其余逻辑被迫硬编码在核心代码中，普通用户与社区开发者无法独立编写插件丰富生态。
2. **浏览器 MV3 安全约束与可编程能力之间的矛盾**：Chromium 与 Firefox 的 Manifest V3 扩展环境严禁动态执行用户脚本（`eval` / `new Function` / 远程代码），但抖音等 SPA 站点当前正在播放视频的作者与简介往往只存在于浏览器实时 DOM 或前端接口响应中。若只允许后端重新抓取 URL，既易丢失当前播放上下文又容易触发平台风控；若放弃可编程能力，又无法满足复杂清洗与全生命周期扩展需求。
3. **缺少面向多语言与 AI 时代的标准化插件开发规范**：社区与 AI 辅助编程工具在为本项目编写插件时，如果没有严格遵循行业标准的契约描述（清单 Schema、配置表单 Schema、标准跨语言接口定义）以及配套的 Agent Skill 脚手架，极易产出格式不规范、难以维护或存在安全隐患的插件。

## Solution

建立遵循 ADR-0012 的全生命周期统一 **Plugin** 平台，采用「浏览器扩展纯声明式 **Capture Rule** + `adm-daemon` 沙箱双轨运行时」的双侧混合架构，并同步交付官方第一方抖音示例插件与符合 `agentskills.io` 规范的插件开发 Skill：

- **双侧混合架构与向上兼容**：每个目录式 **Plugin** 包含标准清单、可选面向浏览器的纯声明式 **Capture Rule**（支持活跃媒体容器作用域、多源命名字段采集与降级链，严格遵守 MV3 CSP 与 ADR-0006 拒绝 DRM 绕过边界）以及运行在 `adm-daemon` 沙箱内的可选可编程逻辑。既有的声明式 **Site Rule** 格式作为纯配置形态平滑兼容进 **Capture Rule** 体系，为后续将内置站点逻辑渐进迁出核心代码奠定统一范式。
- **全生命周期扩展能力与双轨标准运行时**：一套 **Plugin** 模型覆盖站点捕获富化、URL 解析、下载前改写、下载完成后处理、**Publish Adapter** 扩展位与桌面端配置表单扩展位。守护进程侧同时提供纯 Rust JavaScript 引擎（`boa_engine`）与严格遵循 WebAssembly Component Model（WIT 规范）的 `wasmtime` 双轨运行时，共享一致的最小默认权限模型、敏感能力显式审批（`network` / `fs` / `process` / `publish`）以及指令步数/燃料与时间熔断机制。
- **JSON Schema Draft 2020-12 单一事实来源**：采用 `https://json-schema.org/draft/2020-12/schema` 统一规范插件清单校验、插件动态设置表单（驱动 Dioxus 0.7 桌面端设置中心「插件」标签页原生渲染）以及核心 Hook 输入/输出契约。
- **官方抖音示例插件（`builtin.douyin`）与 Wasm WIT 范本**：首期交付真实可用的内置 JavaScript 抖音插件，精准采集当前播放视频的作者、简介与作品 ID，默认按 `{author} - {description}` 清洗生成文件名并在悬浮条与 **Download Offer** 确认窗实时展示，同时通过 `settings_schema` 暴露命名模板、去 `#话题`、最大长度等可配置项；配套最小 Wasm Component（WIT）示例与端到端测试验证双轨运行时均真实可用。
- **AI 时代标准插件开发 Skill 与 Codex Plugin 包装**：在仓库内交付严格遵循 `https://agentskills.io/specification` 的 `adm-plugin-authoring` Skill（包含完整 WIT 接口参考、JSON Schema 2020-12 规范、初始化脚手架与离线校验脚本、JS 与 Rust-WIT 模板），并同步提供仓库级 Codex Plugin 包装，让开发者与 AI 能一键生成规范、可校验、即插即用的 ADM 插件。

## User Stories

### 抖音官方示例插件与浏览器实时富化体验
1. 作为抖音视频下载用户，当我在抖音视频详情页打开视频时，我希望 ADM 自动提取该视频的真实作者昵称与视频简介并清洗为 `{author} - {description}` 格式的文件名，直接回填到浏览器悬浮下载条和 **Download Offer** 确认窗，不再使用笼统的网页 `<title>`（如「抖音」或带站点尾缀的杂乱标题）。
2. 作为在抖音推荐流或作者主页浏览的用户，当页面 DOM 中同时挂载着上一条、当前播放和下一条预加载视频卡片（或通过 `modal_id` 弹窗播放）时，我希望浏览器扩展能基于当前活跃视频容器精准定位正在播放那一条视频的作者、简介与作品 ID，避免抓错相邻视频的元数据。
3. 作为抖音视频下载用户，当某条抖音视频缺少简介或作者字段时，我希望抖音插件按确定性降级链优雅回退（有作者无简介则使用 `{author} - {video_id}`，仅有简介则使用 `{description}`，均缺失时清洗页面标题去掉站点尾缀或回退系统默认命名），始终产出合法、干净、跨操作系统安全的文件名。
4. 作为抖音视频下载用户，我希望在桌面端设置中心的「插件」标签页直接调整抖音插件的配置项（如自定义命名模板、开关是否自动移除 `#话题` 标签、设置最大文件名长度、开关作者名前 `@` 清洗），保存后下一次捕获立即生效，无需编辑代码或重启应用。
5. 作为使用悬浮下载条预览下载的用户，我希望在插件完成捕获富化后，不仅看到规范化文件名，还能看到插件附带的轻量展示元数据（如作者标签、平台标记）以及筛选/重排后的合理媒体流候选项。

### 插件包管理、双源加载、热重载与便携模式
6. 作为高级用户或插件开发者，我希望将自己编写的插件目录直接放入 ADM 数据目录的 `plugins/<plugin-id>/` 下，在桌面端点击热重载（或触发本地目录/Zip 导入）即可立即被 `adm-daemon` 识别并同步新的 **Capture Rule** 到已连接的浏览器扩展，无需重启守护进程或重打包浏览器扩展。
7. 作为希望微调官方默认行为的用户，我希望通过在本地 `plugins/` 目录下放置与内置第一方插件同 ID 的目录来直接覆盖内置插件，移除本地目录后自动恢复为官方内置版本，以便安全地二次定制与调试。
8. 作为使用便携模式（`--data-dir`、`ADM_DATA_DIR` 或 `portable.flag`）在多台设备间同步配置的用户，我希望所有第三方 **Plugin**、插件配置值、权限授权记录与插件私有数据目录都随 ADM 数据目录统一存放与迁移。
9. 作为希望灵活控制扩展行为的用户，我希望在桌面端插件列表中随时单独启用或禁用任意内置插件或用户插件；禁用某个插件后，其 **Capture Rule** 立即从浏览器扩展卸载且所有钩子停止触发。
10. 作为从旧版本升级的用户，我希望原先通过设置页导入和保存的声明式 **Site Rule** 继续无缝生效，并且原有 JSON 导入入口作为纯配置兼容方式保留，不会因插件平台引入而破坏既有站点规则。

### 多插件协作、优先级管线与故障隔离
11. 作为同时安装多个插件的用户（例如既启用内置抖音插件，又额外安装一个自定义的通用命名格式化或归档分类插件），我希望多插件按确定性优先级顺序依次协作执行：单值决策钩子（如最终文件名、默认 **Category** / 子目录、URL 解析）采用「首个非空胜出，返回空则顺延」策略，增量累加钩子（如附加元数据、额外流/字幕线索、下载后处理）按序链式合并。
12. 作为普通下载用户，当某个第三方插件出现语法错误、清单不符合 Schema、返回非法数据结构、抛出运行时异常或陷入死循环时，我希望系统自动熔断并跳过该问题插件，继续执行后续插件或系统默认下载逻辑，同时在桌面端该插件条目上清晰展示可读的诊断错误信息，绝不影响我的正常下载。
13. 作为在桌面端直接粘贴视频页面 URL（而非通过浏览器扩展点击）的用户，我希望具备 `on_resolve_url` 能力并获授相应域名 `network` 权限的插件能介入解析目标页面并返回下载任务所需的直链/媒体信息与规范文件名。
14. 作为自动化整理素材的用户，我希望插件能够接入下载前钩子（`before_download`，动态修正请求头、Referer 或最终文件名）和下载完成后异步钩子（`after_download`，执行整理元数据、生成附带描述文件或触发后续动作），且后处理失败不会将已完成的 **Download Task** 错误标记为失败。

### 安全边界、能力权限审批与合规基线
15. 作为普通桌面用户，当我安装一个零敏感权限的纯站点采集与命名插件（仅处理扩展采集上下文并返回文件名或流排序）时，我希望它开箱即用默认激活，避免被多余的安全弹窗打扰。
16. 作为注重系统安全的用户，当我导入或扫描到一个声明了敏感权限（`network` 域名白名单、`fs` 受限目录访问、`process` 受控外部工具或 `publish` 发布能力）的第三方插件时，我希望它首次加载处于「待授权（未启用）」状态，由我在桌面端清楚审阅每一项权限及目标域名/目录范围并手动批准后才会激活；若该插件后续更新并新增了未批准的敏感权限，系统应自动挂起并要求重新审批。
17. 作为普通用户，我希望所有插件运行在严格沙箱中，受循环步数/燃料上限、递归深度与单次执行超时约束，且插件绝不能访问未经授权的本地目录、系统敏感文件、其他插件私有数据或 **Site Login** / **Publish Account** 的原始凭据。
18. 作为遵循合规基线的用户，我希望插件系统延续 ADR-0006 对版权加密流的明确立场：任何插件接口均不提供 DRM 解密或绕过能力，DRM 视频在悬浮条中保持灰显提示并继续允许独立下载公开 **Subtitle Track**。

### 桌面端动态配置 UI 与多语言标准插件开发生态
19. 作为第三方插件作者，我希望用标准 JavaScript 编写 `manifest.json` + `plugin.js` 即可零编译上手开发站点插件，同时在编辑器中通过 `$schema` 指向仓库提供的 JSON Schema Draft 2020-12 文件获得完整的字段自动补全、文档提示与实时错误检查。
20. 作为需要高性能解析或熟悉 Rust / Go 等静态语言的插件作者，我希望能够严格按照仓库公开的 WebAssembly Component Model（WIT）接口定义编译 `.wasm` 组件插件，并在 `adm-daemon` 的 `wasmtime` 引擎中获得与 JS 插件完全一致的生命周期钩子、能力权限桥与可观测行为。
21. 作为插件作者，我希望只需在 `manifest.json` 中使用标准 JSON Schema Draft 2020-12 定义 `settings_schema`（含字段标题、说明、默认值、枚举、数字范围、正则约束等），`adm-desktop` 的设置中心「插件」标签页就能自动以与桌面端一致的视觉主题渲染出开箱可用的配置表单，而无需我手写任何 Rust/Dioxus 前端代码；同时未来架构已预留高级插件扩展独立沙箱 WebView 面板与自定义 **Publish Adapter** 的声明位。
22. 作为使用 AI 编程助手（如 Claude Code、Codex 等）编写新站点插件（例如 B 站、YouTube、小红书或任意小众站）的开发者或终端用户，我希望直接借助仓库自带且符合 `https://agentskills.io/specification` 规范的 `adm-plugin-authoring` Skill（及其 Codex Plugin 包装），让 AI 读取权威 WIT 接口、JSON Schema 2020-12 规范、模板与校验脚本，端到端生成并通过离线规范校验的完整插件包，放入目录即可直接运行。

## Implementation Decisions

### 1. 架构边界与 ADR 对齐
- 严格遵循单核心守护进程架构（ADR-0001）、统一本地 WebSocket IPC（ADR-0004）、浏览器 Shadow DOM 悬浮条（ADR-0002）、声明式采集与拒绝 DRM 绕过基线（ADR-0006）、Dioxus 0.7 纯 Rust 桌面端（ADR-0011）以及本里程碑确立的统一插件平台架构（ADR-0012）。
- `adm-daemon` 独占插件发现、Schema 校验、权限状态管理、沙箱执行调度与 **Capture Rule** 聚合下发；浏览器扩展与 Dioxus 桌面端均不直接加载磁盘插件代码或直连 SQLite。
- 引入独立插件域核心模块（如 `adm-plugin` crate），聚合 JSON Schema Draft 2020-12 校验器（离线模式，不发外网拉取元 Schema）、清单与契约类型、双轨运行时引擎（`boa_engine` JS + `wasmtime` Component Model / WIT）、权限策略检查器以及官方内置插件资产，避免插件运行时细节污染传输引擎（`adm-core`）或存储细节。

### 2. 插件包结构、发现与双源覆盖机制
- **目录式插件包规范**：每个插件目录包含必需的清单文件（`manifest.json`），以及按运行时与能力声明可选包含的入口脚本（`plugin.js`）或标准 Wasm Component 产物（`plugin.wasm`）、可选多语言文案目录与图标资源。
- **双源加载与优先级**：启动及手动热重载时加载内置第一方插件与 `<data_dir>/plugins/<plugin-id>/` 用户目录插件；用户目录中同 ID 插件整体覆盖内置版本，并显式标记来源与覆盖态。支持从本地目录或 Zip 归档安全导入（防 Zip Slip 路径穿越、校验插件 ID 合法性与清单 Schema 后再原子落盘）。
- **与历史 Site Rule 的统一收敛**：保留既有 `site_rules` 持久化表与导入 IPC 作为向上兼容入口；守护进程将所有已启用插件声明的 **Capture Rule** 与兼容层 **Site Rule** 统一编译为版本化规则集合，通过现有配置推送通道热同步至全部已连接浏览器扩展与标签页。

### 3. JSON Schema Draft 2020-12 单一事实来源与能力宣言
- 所有标准 Schema 均显式声明 Draft 2020-12 元 Schema URI，并在宿主侧采用纯离线方式编译与校验：
  - **插件清单 Schema**：约束插件 ID（反向域名/点分规范如 `builtin.douyin` / `community.example`）、语义版本、运行时类型（`declarative` | `js` | `wasm`）、入口路径、优先级权重、支持的扩展点（`capabilities`：`capture` | `resolve_url` | `download_hooks` | `publish` | `ui`）、权限申请（`permissions`：`network` 域名白名单、`fs` 受限范围、`process` 工具白名单、`publish` 平台范围）、浏览器 **Capture Rule** 声明、以及内嵌的 `settings_schema`。
  - **插件配置 Schema（`settings_schema`）**：允许插件使用标准 Draft 2020-12 JSON Schema 声明用户可配置项（布尔开关、字符串/模板、枚举下拉、整数/数值范围、默认值、标题与描述）；守护进程在读取默认配置与保存用户修改前均执行严格 Schema 校验，桌面端同一模型驱动动态表单渲染。
  - **核心 Hook 契约 Schema**：分别定义 `on_capture_enrich`、`on_resolve_url`、`before_download`、`after_download` 的请求与响应 JSON Schema，作为 JS 插件、WIT 类型映射、文档与 Skill 测试的统一契约基准。

### 4. 双轨沙箱运行时、WIT 规范与权限/熔断状态机
- **双轨执行引擎**：
  - **JavaScript 引擎（`boa_engine`）**：复用仓库现有纯 Rust JS 引擎，每个插件调用在隔离上下文执行，设置严格循环步数上限、递归深度上限与墙钟超时，注入受控宿主桥（只读配置读取、受控日志、经权限网关校验的网络/文件能力）。
  - **WebAssembly Component Model 引擎（`wasmtime`）**：采用精简裁剪特性集（`runtime` + `cranelift` + `component-model`），编写正式的 WIT 世界与接口定义（涵盖宿主导入能力接口与插件导出生命周期钩子接口，包含结构化类型及与 Draft 2020-12 对齐的配置/元数据载荷），通过 `fuel` 机制与异步 epoch/超时中断强制熔断，与 JS 运行时对外呈现一致的错误处理与能力边界。
- **权限审批与插件激活状态机**：
  ```
  Discovered
    --(manifest invalid / runtime load error)--------------> Invalid (展示诊断错误)
    --(builtin OR zero sensitive permissions)--------------> Active
    --(third-party AND declares sensitive permissions)-----> PendingApproval
  PendingApproval --(user approves current permission set)-> Active
  Active --(user disables)---------------------------------> Disabled
  Active --(plugin upgraded & requests NEW permission)-----> PendingApproval
  Disabled --(user enables & permissions approved)---------> Active
  ```
- **SQLite 增量持久化（`adm-store`）**：新增插件运行状态表（记录 `plugin_id`、启用态、`approved_permissions_hash` / 已批准权限清单、用户保存的 `settings_json`、最近诊断摘要与更新时间），严禁存储外部凭据原文。

### 5. 浏览器扩展多源声明式 Capture Rule 与实时富化管线
- **Capture Rule 采集原语**：向上兼容旧 **Site Rule** 所有字段（域名匹配、标题选择器、媒体/字幕 URL 模式、JSONPath 与正则），新增命名字段采集表（`fields`）与活跃媒体容器作用域定义（`active_media_scope`）：
  - 每个命名字段支持有序候选来源列表（按优先顺序降级直到命中非空值）：
    1. 作用域 DOM 提取：以当前活跃/正在播放 `<video>` 向上查找匹配的容器为优先查询范围（例如抖音推荐流当前激活卡片或 `modal_id` 弹窗），依次尝试多组 CSS 选择器并提取文本或指定属性，找不到再回退整页查询；
    2. 页面主世界只读全局对象路径提取：按安全路径段读取页面已有只读数据（支持声明式 URL 解码与 JSON 反序列化，如 SSR 注水数据、播放器初始对象）；
    3. 网络响应 JSON 抽取：复用现有主世界非破坏式响应旁路，命中 URL 模式后按声明路径提取目标字段及用于与视频关联的键（如 `aweme_id` / 视频流标识）随快照一并上送。
- **两阶段触发与确定性调度管线**：
  - **捕获富化阶段（`on_capture_enrich`）**：扩展完成流检测与声明式字段采集后，向 `adm-daemon` 发送捕获富化请求；守护进程按固定优先级（用户覆盖/高优先级 > 精确域名 > 通配子域 > 全局 `*` > 内置默认）依次调度已激活插件：
    - 单值决策字段（规范化文件名、推荐 **Category** / 子目录）采用首个非空胜出；
    - 累加字段（展示标签、附加元数据、候选流/字幕增补与重排）链式合并；
    - 单次富化总超时严格控制在低延迟预算内，单插件失败即时记录诊断并跳过，结果即时回填扩展悬浮条并在用户点击下载时进入 **Download Offer** 确认窗。
  - **任务生命周期阶段**：桌面端粘贴 URL 发起解析时按同优先级调度 `on_resolve_url`（受 `network` 白名单管控）；任务入队启动下载前执行 `before_download`（允许改写请求头/文件名，绝不允许绕过 DRM 或越权读取凭据）；下载进入 `Completed` 后在后台异步触发 `after_download` 后处理钩子（错误隔离不影响任务成功状态）。
  - **未来扩展位预留**：清单能力宣言与 IPC 摘要同步预留 `publish`（第三方 **Publish Adapter**）与 `ui`（独立沙箱 WebView 面板）能力标识，首期拒绝未实现的运行时调用并明确提示能力阶段，避免后续生态演进破坏清单兼容性。

### 6. 官方内置抖音插件（`builtin.douyin`）规范
- 以内置 JS 插件形式分发，零敏感权限，开箱即用，并作为社区编写站点插件的示范范本：
  - **Capture Rule**：匹配抖音主站及短链/播放域，声明活跃媒体容器作用域（覆盖推荐流活跃播放卡片、`modal_id` 弹窗与单视频详情页），多源采集 `author`（作者昵称）、`description`（视频文案/简介）、`video_id`（作品 ID）与接口/SSR 辅助字段。
  - **命名与清洗逻辑（`on_capture_enrich`）**：清洗作者名前导 `@`、压缩多行换行与冗余空白、移除站点标题后缀（如 `- 抖音` / `抖音-记录美好生活`）、按配置决定是否剥离 `#话题` 标签、过滤跨平台非法文件名字符并按字节/字符上限安全截断。
  - **降级链**：作者与简介齐全 -> 按模板（默认 `{author} - {description}`）合成；仅作者 + 作品 ID -> `{author} - {video_id}`；仅简介 -> `{description}`；全缺失 -> 清洗页面标题或返回 `null` 交由系统默认命名。
  - **可配置项（Draft 2020-12 `settings_schema`）**：暴露命名模板、是否移除 `#话题`、是否剥离作者 `@` 前缀、最大文件名长度上限与是否附加作品 ID 后缀等常用开关。

### 7. Dioxus 0.7 桌面端设置中心「插件」标签页与统一 IPC
- **统一 IPC 契约升级（`adm-ipc`）**：新增查询插件列表与详情（含源码来源、运行时类型、状态、权限清单与审批状态、诊断错误、`settings_schema` 与当前配置值）、启用/禁用插件、批准/撤销敏感权限、保存插件配置（含服务端 Schema 校验错误回传）、热重载插件目录、导入本地目录/Zip 插件包、扩展侧捕获富化请求/响应，以及配置热推送增量承载编译后的 **Capture Rule**。
- **桌面端「插件」标签页（`adm-desktop`）**：集成在现有设置中心中，提供插件列表、来源/运行时徽标（内置/用户、声明式/JS/Wasm）、启停开关、待授权敏感权限显式审阅确认区、基于 Draft 2020-12 `settings_schema` 自动渲染的原生样式配置表单（开关、文本输入、数字步进、下拉枚举、说明提示与校验反馈）、重载/导入按钮及诊断日志视图；原有「捕获与规则」标签页继续保留历史 **Site Rule** 导入入口。

### 8. AI 插件开发 Skill 与 Codex Plugin 双形态落盘
- 在仓库标准位置建立严格遵循 `https://agentskills.io/specification` 的 `adm-plugin-authoring` Skill：
  - `SKILL.md` 聚焦清晰的触发描述、开发工作流决策树（纯声明式 vs JS 插件 vs Wasm WIT 插件）、权限最小化原则与离线验证闭环；
  - `references/` 收录与宿主代码保持单一事实来源对齐的 WIT 接口定义说明、Draft 2020-12 清单与配置 Schema 参考、**Capture Rule** 编写指南及抖音插件拆解；
  - `scripts/` 提供跨平台初始化脚手架脚本（一键生成规范插件目录）与基于同一 Draft 2020-12 Schema 的离线校验脚本；
  - `assets/` 提供即改即用的 JS 插件模板与 Rust Wasm Component（WIT）最小模板。
- 同步在仓库创建规范的 Codex Plugin 包装清单及仓库级 `marketplace.json` 条目，使遵循 Agent Skills 规范与 Codex Plugin 生态的各类 AI 工具均能直接发现和调用。

## Testing Decisions

### 测试哲学
- 坚持**行为驱动、黑盒优先**：只断言对外可观测行为（最终生成的 **Download Offer** / **Download Task** 文件名与元数据、IPC 协议往返、SQLite 持久化状态、沙箱权限拦截与熔断效果、浏览器采集输出、桌面端表单状态与校验反馈、Skill 规范校验通过率），不测试私有辅助函数实现细节。
- 最大限度复用仓库现有最高层集成测试接缝，避免引入分散脆弱的底层 mock。

### 核心测试接缝（Seams）
1. **后端最高层主接缝（复用 `adm-daemon` 隔离集成测试 + 本地 WebSocket IPC + 本地模拟 HTTP 服务器 + 临时便携 `--data-dir`）**：
   - 端到端验证双源发现与同 ID 用户覆盖、热重载与本地目录/Zip 导入（含防路径穿越）、JSON Schema Draft 2020-12 对清单与用户配置的校验拦截、零权限默认激活与敏感权限待授权/审批/升级重审状态机、网络白名单拦截、历史 **Site Rule** 向上兼容。
   - 端到端验证 `boa_engine`（JS）与 `wasmtime` Component Model（WIT）双轨运行时执行、多插件优先级管线（单值胜出 + 累加合并）与故障/死循环/超时熔断降级。
   - 端到端验证内置抖音插件 `builtin.douyin` 的 `on_capture_enrich` 完整链路（作者+简介命名、去除 `@` 与可选去 `#话题`、长度截断、缺失降级链、配置修改即时生效直至落盘 **Download Offer** 与 **Download Task**），以及 `on_resolve_url`、`before_download`、`after_download` 生命周期钩子行为与故障隔离。
2. **浏览器扩展声明式采集接缝（复用扩展 Node 自动化测试框架）**：
   - 构造贴近真实网页结构的 DOM 样本（覆盖抖音单视频详情页、推荐流多卡片并存与 `modal_id` 弹窗）、页面主世界全局对象样本与接口响应 JSON 样本，验证 **Capture Rule** 的活跃媒体容器作用域定位、多源字段降级采集、历史 **Site Rule** 兼容，以及向守护进程请求富化并将插件结果回填至悬浮条模型与 **Download Offer** 载荷的完整行为。
3. **桌面端设置中心接缝（复用 `adm-desktop` 集成测试与状态归约测试）**：
   - 通过连接隔离测试 `adm-daemon` 的真实 IPC 客户端及视图投影单元测试，端到端验证设置中心「插件」标签页的列表同步、启停切换、敏感权限审批流、由 Draft 2020-12 `settings_schema` 自动生成的动态表单渲染与非法配置错误回显、热重载/导入与诊断错误展示。
4. **生态规范与 Skill 资产验证接缝（离线自动化校验）**：
   - 使用同一套 Draft 2020-12 Schema 与真实插件宿主加载器验证内置抖音插件、Wasm WIT 示例组件以及 Skill 脚手架生成的插件模板包均能零错误加载并执行预期钩子；通过 `agentskills.io` 规范校验器与 Codex Plugin 清单校验确保 Skill 资产严格合规。

## Out of Scope

- **远程官方插件市场、在线评分分发中心与插件自动更新服务器**（首期聚焦本地目录、手动热重载与本地目录/Zip 导入）。
- **将现有 B 站与 YouTube 硬编码解析/配对/字幕逻辑在首期全量迁移出核心代码**（首期先以抖音官方插件验证范式与 API 稳定度，B 站与 YouTube 作为后续按同一范式迁出的增量工单）。
- **插件自定义独立 HTML/JS 沙箱 WebView 面板的运行时加载**（首期在清单 `capabilities` 中预留 `ui` 扩展位，桌面端配置统一通过 Draft 2020-12 `settings_schema` 原生渲染）。
- **将内置 `biliup` / `douyin-open-cli` 重构为第三方外部发布插件或开放进程型 JSON-RPC 插件运行时**（首期在清单中预留 `publish` 能力位与权限模型，延续 ADR-0009 既有发布适配器实现）。
- **绕过或解密 Widevine / FairPlay / PlayReady 等 DRM 保护流的插件能力**（严格坚守 ADR-0006 合规边界）。
- **依赖开启浏览器开发者模式的 `chrome.userScripts` 动态脚本注入**（严守 MV3 标准商店分发路线）。

## Further Notes

### 与已沉淀领域文档的对应关系
- **领域词典**：`GLOSSARY.md`（已正式确立 **Plugin**、**Capture Rule**，并更新 **Site Rule** 与 **Publish Adapter** 边界）
- **架构决策记录**：`docs/adr/0012-unified-plugin-platform-hybrid-runtime.md`（明确承接 `ADR-0006` 声明式采集与 DRM 合规基线）

### 演进路线提示
- 首期完成插件平台框架、双轨运行时（JS + Wasm WIT）、抖音官方内置插件、桌面端插件管理与动态表单，以及 `adm-plugin-authoring` Skill 闭环后，后续社区与团队即可直接复用该 Skill 将 B 站、YouTube 等站点的命名、流筛选与元数据规则平滑迁移为第一方或社区 **Plugin**。
