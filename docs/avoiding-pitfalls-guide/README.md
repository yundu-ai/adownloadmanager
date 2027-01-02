# ADM 研发避坑指南

本指南基于 `adownloadmanager` 仓库历史开发会话的原始记录整理，沉淀真实发生过的线上故障、测试与 CI 陷阱、跨平台封装问题、内核不变量缺陷以及 Agent 协作误判。每条记录均保留原始会话坐标与脱敏证据摘录（统一归档于 [evidence.gz](./evidence.gz)），供后续开发者与 AI 代理在改动相关模块前直接查阅。

## 如何使用本指南

- **先按主题查目录**：改动 CI/测试看 `01`，改扩展与流媒体混流看 `02`，改 Rust 内核/IPC/SQLite 看 `03`，改桌面端与官网前端看 `04`，发版与 Cloudflare 部署看 `05`，多会话与工具链协作看 `06`。
- **查看某条坑点的原始证据**：无需手动解压，直接在仓库根目录执行：
  ```bash
  search evidence show --guide docs/avoiding-pitfalls-guide --id DATA-01
  ```
- **状态口径说明**：`已验证解决` 仅覆盖会话中通过真实命令、测试或线上实测确认的范围；涉及实网播放、外部主机或后续提交尚未在原会话复测的条目，均在正文中明确列出未验证边界。

<!-- BEGIN:auto-index -->
## 主题索引

| 主题 | 独立记录 | 引用入口 | 覆盖 |
| --- | --- | --- | --- |
| [验证、测试隔离与 CI 门禁](./01-verification-and-ci.md) | 5 | 0 | 覆盖静态检查脚本失效、跨平台 CI 测试环境污染、生成类型产物依赖与本地代理干扰回环测试。 |
| [浏览器扩展与流媒体混流](./02-media-and-extension.md) | 5 | 0 | 覆盖音视频分离流无声与不同步、推荐流串轨下错视频、扩展内存泄漏、CORS 响应头报错及交互反馈缺失。 |
| [Rust 内核、守护进程通信与安全边界](./03-core-and-runtime.md) | 6 | 0 | 覆盖守护进程断连、分段写入数据损坏、解析器 OOM/溢出、热路径写放大、本地安全红线与 SQLite 迁移分叉。 |
| [桌面端 GUI 与 Web 官网前端](./04-ui-and-web.md) | 5 | 0 | 覆盖跨平台中文字体轮廓陷阱、Tailwind CSS v4 语法/层级覆盖、Ironside 组件状态重建、SSR 序列化报错与布局裁切。 |
| [部署、发版打包与外部依赖边界](./05-deploy-and-release.md) | 4 | 0 | 覆盖 GitHub Actions 发版四连阻塞、Workers 共享 IP 限流与假资产兜底、Cloudflare 部署配置漂移及第三方站点/CLI 能力边界。 |
| [Agent 协作、工作区并发与工程流程](./06-agent-and-workflow.md) | 5 | 0 | 覆盖多会话并发覆写、子代理限流与磁盘爆满、本机 Git 凭据错配、旧进程误导与文件规范漂移。 |

**30 条独立记录，0 个去重引用入口，分为 6 个主题。**

## 全部记录

| ID | 坑点 | 主题 | 严重度 | 状态 |
| --- | --- | --- | --- | --- |
| [AGENT-01](./06-agent-and-workflow.md#agent-01) | 多会话并发修改同一仓库覆写配置并推进 `main`，靠 `update_ref` CAS 拦下数据覆盖 | Agent 协作、工作区并发与工程流程 | 高 | 已验证解决 |
| [AGENT-02](./06-agent-and-workflow.md#agent-02) | 高并发派发重型子代理密集触发小时级 429 限流，多 Worktree 编译撑爆本机磁盘（`os error 28`） | Agent 协作、工作区并发与工程流程 | 中 | 仅缓解 |
| [AGENT-03](./06-agent-and-workflow.md#agent-03) | `gh auth status` 显示有管理员权限却无法 `git push`：macOS `osxkeychain` 缓存旧账号抢占凭据 | Agent 协作、工作区并发与工程流程 | 中 | 已定位待复验 |
| [AGENT-04](./06-agent-and-workflow.md#agent-04) | 只跑 `cargo test` 未重编重启运行中进程导致用户看到旧界面；机械照搬 Skill 资产与跨语言脚本污染仓库 | Agent 协作、工作区并发与工程流程 | 中 | 已验证解决 |
| [AGENT-05](./06-agent-and-workflow.md#agent-05) | 增量改动反复突破单文件 500 行硬红线，以及 Dioxus `rsx!` 格式化插值与 `oxc_str::JSStr` 语法细节 | Agent 协作、工作区并发与工程流程 | 低 | 已验证解决 |
| [AUTH-01](./03-core-and-runtime.md#auth-01) | 四类本地安全边界缺陷：Windows `cmd /C start` 注入、宽泛 WS Origin、凭据外泄与 Token 并发分裂 | Rust 内核、守护进程通信与安全边界 | 高 | 已验证解决 |
| [DATA-01](./03-core-and-runtime.md#data-01) | 守护进程继承失效 TTY 后 `tracing` 写 `stderr` 触发 panic，导致本地 WS 每 250ms 秒断 | Rust 内核、守护进程通信与安全边界 | 高 | 已验证解决 |
| [DATA-02](./03-core-and-runtime.md#data-02) | 分段下载写盘前先推进游标致永久全零空洞，叠加 `.admpart` 自删与取消信号 TOCTOU | Rust 内核、守护进程通信与安全边界 | 高 | 已验证解决 |
| [DATA-03](./03-core-and-runtime.md#data-03) | 畸形 MP4/批量模式/FTP 输入可触发 103 GiB OOM、Release 必崩与 RFC 4217 死锁 | Rust 内核、守护进程通信与安全边界 | 高 | 已验证解决 |
| [DATA-04](./03-core-and-runtime.md#data-04) | 热路径锁串行化与写放大：开启配额后每 Chunk 同步写 SQLite 且每请求重建 Boa JS VM | Rust 内核、守护进程通信与安全边界 | 高 | 已验证解决 |
| [DB-01](./03-core-and-runtime.md#db-01) | 并行分支 SQLite 迁移版本分叉导致 `no such table: site_rules` 与 `u64 → i64` 截断隐患 | Rust 内核、守护进程通信与安全边界 | 中 | 已验证解决 |
| [DEPLOY-01](./05-deploy-and-release.md#deploy-01) | 首次发版四连阻塞：`macos-14` runner 退役零执行、Windows NSIS `.Source` 崩溃、macOS `hdiutil` 误报磁盘满与未打 tag 不打包 | 部署、发版打包与外部依赖边界 | 高 | 已验证解决 |
| [DEPLOY-02](./05-deploy-and-release.md#deploy-02) | Cloudflare Workers 调 `api.github.com` 遭共享 IP 限流 403，且错误仓库 Slug 曾伪造 404 安装包 | 部署、发版打包与外部依赖边界 | 高 | 已验证解决 |
| [DEPLOY-03](./05-deploy-and-release.md#deploy-03) | `cf deploy` 生产部署四处陷阱：双配置冲突、`bindings.secret()` 阻塞发布、端口错位与 16 处写死外部域名 `adm.dev` | 部署、发版打包与外部依赖边界 | 高 | 已验证解决 |
| [DEPLOY-04](./05-deploy-and-release.md#deploy-04) | 外部工具与站点先验假设失真：`bilibili-cli`/`douyin-open-cli` 无投稿接口且 `downsub.com` 受 Cloudflare 403 质询 | 部署、发版打包与外部依赖边界 | 中 | 已验证解决 |
| [MEDIA-01](./02-media-and-extension.md#media-01) | 抖音等分离流先无声后音画不同步：双轨 fMP4 缺少样本表、`tfdt` 偏移与推荐流 `l=` 串轨 | 浏览器扩展与流媒体混流 | 高 | 部分解决 |
| [MEDIA-02](./02-media-and-extension.md#media-02) | 抖音推荐流「张冠李戴」下错首屏视频，且曾退回网页 `<title>` 与硬编码 `.mp4` | 浏览器扩展与流媒体混流 | 高 | 部分解决 |
| [MEDIA-03](./02-media-and-extension.md#media-03) | 全网 `fetch` 无界 `resp.clone()` 与无节流 `MutationObserver` 导致标签页卡死与内存泄漏 | 浏览器扩展与流媒体混流 | 高 | 部分解决 |
| [MEDIA-04](./02-media-and-extension.md#media-04) | 跨域 XHR 调用 `getResponseHeader("content-range")` 触发浏览器原生控制台报错 | 浏览器扩展与流媒体混流 | 低 | 已验证解决 |
| [MEDIA-05](./02-media-and-extension.md#media-05) | 视频点击下载绕过确认弹窗无可见反馈，悬浮条挡内容且扩展外泄 `X-ADM-*` 内部头 | 浏览器扩展与流媒体混流 | 中 | 已验证解决 |
| [UI-01](./04-ui-and-web.md#ui-01) | 桌面端中文乱码：仅查 Windows 字体、macOS `PingFangUI.ttc` 私有 `hvgl` 轮廓与 Linux 可变字体高 16 位索引 | 桌面端 GUI 与 Web 官网前端 | 高 | 部分解决 |
| [UI-02](./04-ui-and-web.md#ui-02) | Tailwind CSS v4 三处静默样式陷阱：`text-[var(--x)]` 误判颜色、`mask` 简写覆盖与未分层 CSS 抢优先级 | 桌面端 GUI 与 Web 官网前端 | 中 | 已验证解决 |
| [UI-03](./04-ui-and-web.md#ui-03) | Ironside Desktop 迁移双轴评审：`build()` 重建 `Signal` 丢输入状态、4 类异步 IPC 回包丢失与本地 `[patch]` 风险 | 桌面端 GUI 与 Web 官网前端 | 高 | 已定位待复验 |
| [UI-04](./04-ui-and-web.md#ui-04) | TanStack Start + `i18next` SSR 序列化报错与 Vite Workers SSR 依赖缓存 500 | 桌面端 GUI 与 Web 官网前端 | 中 | 已验证解决 |
| [UI-05](./04-ui-and-web.md#ui-05) | 硬编码 SVG 坐标致首页连线悬空、弱视差形同静止，以及桌面顶栏 `overflow: hidden` 裁切弹窗 | 桌面端 GUI 与 Web 官网前端 | 中 | 已验证解决 |
| [VER-01](./01-verification-and-ci.md#ver-01) | `oxlint --fix` 写进 CI `lint` 脚本掩盖报错，43 个未格式化文件漏网 | 验证、测试隔离与 CI 门禁 | 高 | 已验证解决 |
| [VER-02](./01-verification-and-ci.md#ver-02) | Linux CI 缺少 `wasm32-wasip2` 目标，修通后暴露 `gsettings` 污染便携模式隔离 `HOME` | 验证、测试隔离与 CI 门禁 | 高 | 已验证解决 |
| [VER-03](./01-verification-and-ci.md#ver-03) | `pnpm typecheck` 在干净环境必报 5 个 Workers 类型错误，隐式依赖 `vite build` | 验证、测试隔离与 CI 门禁 | 中 | 已验证解决 |
| [VER-04](./01-verification-and-ci.md#ver-04) | 本机系统代理拦截回环测试返回 502，以及单测移入子目录后相对路径少退一级 | 验证、测试隔离与 CI 门禁 | 中 | 已验证解决 |
| [VER-05](./01-verification-and-ci.md#ver-05) | 全仓迁移 Tailwind CSS v4 触发 `pnpm` 构建脚本拦截、格式化漂移与 Rust CSS 字符串断言失败 | 验证、测试隔离与 CI 门禁 | 中 | 已验证解决 |

## 统计

- 独立记录：**30**；去重引用入口：**0**
- 批次：`2026-12-20`
- 严重度：中 12 · 低 2 · 高 16
- 状态：仅缓解 1 · 已定位待复验 2 · 已验证解决 23 · 部分解决 4
- 带归档证据：30
<!-- END:auto-index -->

## 审阅范围与覆盖边界（基线批次 `2026-12-20`）

| 维度 | 统计与说明 |
| :--- | :--- |
| 扫描来源（已接入适配器） | `magent`（104 个候选文件，104 命中）、`dsh`（14 个候选文件，2 命中；注册表 `2/2` 完整）、`claude-code`（22 个候选文件，1 命中）、`agy`（0 候选）、`copilot`（0 命中） |
| 命中会话总数 | **107** 个（全部解析至 EOF，0 条解析错误），剔除当前自审会话 `magent:01a293d9-d282-7d93-90d0-a57c9cc253b9` 后为 **106** 个历史会话 |
| 语义完整审阅 | **34** 个会话全量连续审阅至 EOF：覆盖全部 **22 / 22** 个顶层交互会话（`magent` 19、`dsh` 2、`claude-code` 1）以及 **12** 个核心评审/审计/修复子会话（含 Ironside Desktop 双轴评审、形式化不变量审计、Git 缺陷考古、性能取证审计与关键修复会话） |
| 暂未展开的子会话 | **72** 个由已审阅顶层会话派生的常规工单执行/Tailwind 迁移子会话（已建清册，后续增量按需展开） |
| 未自动覆盖的外部来源 | 宿主机存在但 CLI 尚未支持的存储目录：`CatPaw`、`CatDesk`、`Gemini CLI`（未纳入自动覆盖统计） |
