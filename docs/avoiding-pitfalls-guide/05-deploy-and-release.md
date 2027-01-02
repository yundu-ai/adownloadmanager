# 05 · 部署、发版打包与外部依赖边界

> 覆盖 GitHub Actions 发版四连阻塞、Workers 共享 IP 限流与假资产兜底、Cloudflare 部署配置漂移及第三方站点/CLI 能力边界。

---

### DEPLOY-01 · 首次发版四连阻塞：`macos-14` runner 退役零执行、Windows NSIS `.Source` 崩溃、macOS `hdiutil` 误报磁盘满与未打 tag 不打包

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` dsh:session-9361fb91-0ed8-4f81-9177-2aa1c0d9cd08 (orig L1097-1729, 2026-12-13) · claude-code:2a91ad6c-bb90-404b-a8a6-9e5793914912 (orig L208-250, 2026-12-14)

- **1. 现象**：用户两次疑惑发版没生效：① 触发 `v0.1.0` 发布时，`macOS (arm64 DMG)` 任务一步没跑就失败，Windows 任务报 `The property 'Source' cannot be found on this object`，`macOS (x86_64 DMG)` 报 `hdiutil: create failed - No space left on device`；② 次日推送 `main` 后所有 Actions 变绿，但 Releases 页面未生成新安装包。
- **2. 排查过程**：通过 `gh api .../jobs` 与拉取完整作业日志逐一查明根因：
  1. **Runner 镜像已退役**：`macOS (arm64 DMG)` 标注 `labels=["macos-14"]`，输出 `runner_name=""`、`steps: []`、1 秒内被平台取消——`macos-14`（及 `macos-13`）托管镜像已于 2025 年 12 月退役。
  2. **PowerShell StrictMode 类型错配**：Windows `packaging/windows/build.ps1` 的 NSIS fallback 分支拿到的是 `FileInfo` 对象，却去读取 `CommandInfo` 才有的 `.Source` 属性，StrictMode 下直接抛错退出。
  3. **`hdiutil` 估算容量偏小**：macOS x86_64 宿主机磁盘其实有富余空间，但 `hdiutil create -srcfolder` 内置容量估算器过小，写入 `ADM.app` 时直接报 `No space left on device`。
  4. **工作流触发条件分离**：推送 `main` 只跑检查型 `CI Web` / `CI Rust`，而 `.github/workflows/release.yml` 的 `publish-release` 严格受 `if: startsWith(github.ref, 'refs/tags/v')` 门控，仅在推送 `v*` 标签时才构建并创建 Release。
- **3. 方案讨论**：前三个打包阻塞直接修改工作流与脚本根治；第四个发布流程痛点通过新增根目录 `xtask/` 提供 `cargo xtask release <patch|minor|major|X.Y.Z>`，统一完成门禁、升版本号、打 tag、`--atomic` 推送与跟踪打包发布。
- **4. 解决与验证**：将 runner 切至 `macos-15`（arm64）与 `macos-15-intel`（x86_64）（`83c2b6c`、`83974bd`）；Windows `build.ps1` 改为解析纯路径再调用（`b05f2db`）；macOS `build_dmg.sh` 改为按载荷 `du` 显式计算并传入 `-size` 与 `-fs HFS+`（`048c77b`）。重跑 `v0.1.0` 发布工作流 `49090532767` 全绿，成功产出 6 个安装包 + 3 个便携包 + `SHA256SUMS.txt` 并实测下载校验通过；新增 `cargo xtask gate` / `release` 并跑通 `--dry-run` 预演与本地全门禁（`b610ac9`）。
- **预防措施**：macOS DMG 打包脚本不要依赖 `hdiutil create -srcfolder` 默认自动定容，始终由 `du` 实测载荷并加余量显式传入 `-size`；PowerShell 脚本处理 `Get-Command` 与 `Get-Item` 回退时统一取字符串路径；定期对照 `actions/runner-images` 检查托管 runner 生命周期，并使用 `cargo xtask release` 规范执行打 tag 发版（切勿挪动已发布的旧版本 tag）。
- 📎 摘录：[evidence.gz](./evidence.gz) → DEPLOY-01

---

### DEPLOY-02 · Cloudflare Workers 调 `api.github.com` 遭共享 IP 限流 403，且错误仓库 Slug 曾伪造 404 安装包

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` dsh:session-9361fb91-0ed8-4f81-9177-2aa1c0d9cd08 (orig L18-1747, 2026-12-13)

- **1. 现象**：用户报告官网 `/download` 页面点击下载链接全部 404；修好仓库地址并正式发布 `v0.1.0` 后，线上 `/download` 页面却仍然显示「安装包尚未发布」。
- **2. 排查过程**：
  - 第一层（404 与造假）：检查 `releases.ts`、桌面端 Quick Update、NSIS `APP_URL` 与 deb `Homepage`，发现默认 `GITHUB_REPO` 被写成了根本不存在的 `adm-project/adownloadmanager`（桌面端甚至指向 `adownloadmanager/...`），且旧代码在拿不到 GitHub Release 时竟**硬编码伪造**了 6 张固定文件名/体积的安装包卡片并统一指到 404 链接。
  - 第二层（上线仍不显示）：执行 `cf observability tail --worker adownloadmanager` 抓线上实时日志，立刻捕获真实报错：`{"level":"warn","message":"release_api_failed","repo":"yundu-ai/adownloadmanager","status":403}`。Cloudflare Workers 共享出口 IP 未携带 GitHub Token 时迅速撞上 `api.github.com` 60 次/小时限流门槛。改造时顺带遇到 `caches.default` 在 Workers TS 类型中报 `TS2339: Property 'default' does not exist on type 'CacheStorage'`。
- **3. 方案讨论**：候选方案是在 Worker 里长期托管个人 GitHub PAT；考虑密钥轮换与泄漏面，最终采纳零密钥方案：优先尝试 REST API，遇 403/失败时无缝回退至 GitHub 公开 Web 路径——请求 `/releases/latest` 的 302 重定向取 tag，再解析 `/releases/expanded_assets/<tag>` HTML 片段提取真实资产名与体积，并按 Cloudflare colo 使用 Cache API 缓存 10 分钟；同时彻底移除伪造安装包逻辑，无发布时诚实展示空状态。
- **4. 解决与验证**：将仓库 Slug 收敛至 `packages/plugin-contract/src/site.ts` 的 `GITHUB_REPO_SLUG = "yundu-ai/adownloadmanager"` 并同步 D1 迁移 `0003_github_repository.sql`（`a2146b4`、`b54fd4c`）；上线兜底解析与缓存逻辑（`722147d`）。实测线上 `/download` 真实列出全部 6 个 `v0.1.0` 资产直链；通过 `cf observability tail` 对比同一 LAX 节点日志，冷缓存 441–582 ms（403 后兜底 200），命中缓存后降至 108–156 ms 且零请求 GitHub。
- **预防措施**：Cloudflare Workers 生产代码严禁强依赖未认证的 `api.github.com`（共享出口 IP 必然触发 403 限流），必须配 Cache API 缓存与非 API 兜底或专用限流令牌；数据拉取失败时必须诚实呈现降级/空状态，严禁编造虚假下载资产误导用户。
- 📎 摘录：[evidence.gz](./evidence.gz) → DEPLOY-02

---

### DEPLOY-03 · `cf deploy` 生产部署四处陷阱：双配置冲突、`bindings.secret()` 阻塞发布、端口错位与 16 处写死外部域名 `adm.dev`

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` dsh:session-24164821-9fef-4290-9b18-fb2dbde440b2 (orig L247-1352, 2026-12-13)

- **1. 现象**：首次发布官网与插件市场到 Cloudflare Workers 时接连暴露四处配置失配：① 同时存在 `cloudflare.config.ts` 与 `wrangler.jsonc`，Vite 插件遇到 `wrangler.jsonc` 会报错提示迁移；② 生产配置与文档默认 `SITE_URL` 写死为 `http://localhost:3000`，而本地 Vite 实际起在 `5173`（生产与本地 OAuth `redirect_uri` 全错）；③ `cf deploy` 因 `bindings.secret()` 声明的 `GITHUB_CLIENT_ID`/`SECRET` 未预填直接失败；④ 全仓 16 个文件把 schema `$id` 和示例域名写死成 `https://adm.dev`——该域名实际解析到陌生人的 Apache 站点，不属于项目账号。
- **2. 排查过程**：逐一核查配置与线上状态：先用小脚本解析 `cloudflare.config.ts` 内的 D1 ID 替代 `wrangler.jsonc`；用一次性探针密钥做受控实验，确认 `cf workers secrets update` 写入的生产密钥在 `cf deploy --prebuilt` 重发新版本后**依然保留**，无需在配置文件里强行用 `bindings.secret()` 阻塞发布；全仓 `grep` 盘点出 `adm.dev` 分布在 9 个 JSON Schema、生成的 `schemas.ts`、文档示例、测试及历史迁移 `0001_seed.sql`。
- **3. 方案讨论**：放弃多处手动维护域名与 `wrangler.jsonc` 双轨；将站点 origin 收敛进无依赖子路径 `@adm/plugin-contract/site` 的单一常量 `SITE_ORIGIN`，由 `sync-schemas.mjs` 自动重写 9 个 schema 的 `$id` 并用 `schemas:check` 拦截漂移；历史迁移 `0001_seed.sql` 保持不可变，通过新增迁移 `0002_hub_site_origin.sql` 修正存量数据。
- **4. 解决与验证**：在 `vite.config.ts` 固定 `server.port: 3000`，在 `cloudflare.config.ts` 由 `SITE_ORIGIN` 推导自定义域名与生产 `SITE_URL`，移除生产期 `bindings.secret()` 阻塞；负向测试手改回 `adm.dev` 成功被 `schemas:check` 拦截（exit 1），重跑 sync 自动恢复；部署至线上后实测 `/api/health`、`GET /schemas/plugin/manifest.schema.json`、`/api/v1/registry.json` 与 `/docs/plugin-authoring` 全返回 200 且 `adm.dev` 残留为 0（提交 `62f65c0`，后随 `025f697`/`3ccf4ed` 顺利切换至 `adownloadmanager.ironside.rs`）。注：当时线上 GitHub OAuth secrets 仍需人工另行写入。
- **预防措施**：公共域名、仓库 Slug 与 Schema Base URL 必须收敛为单一事实来源常量，并配自动生成脚本 + 负向门禁检查，严禁在文档、测试与 Schema 中散落写死占位域名；使用 Cloudflare `cf deploy` 时，将运行期外部 OAuth 密钥独立于构建配置管理，避免“未配密钥连站点都发不出去”。
- 📎 摘录：[evidence.gz](./evidence.gz) → DEPLOY-03

---

### DEPLOY-04 · 外部工具与站点先验假设失真：`bilibili-cli`/`douyin-open-cli` 无投稿接口且 `downsub.com` 受 Cloudflare 403 质询

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a262e6-db8c-76a3-b752-50e5afc79d9e (orig L5-43, 2026-12-11)

- **1. 现象**：用户提出接入 `bilibili-cli`、`douyin-open-cli` 直接发布视频到 B 站和抖音，并在字幕直连失败时通过 `https://downsub.com/` 下载字幕。若按直觉直接开工写后台调用代码，三条链路都会彻底走不通。
- **2. 排查过程**：在写方案与代码前，先对本地技能源码、PyPI/GitHub 最新版与目标站点做了实测核查，取得 3 条决定性事实：
  1. `bilibili-cli`（`v0.6.2`）仅支持 `dynamic-post`/`dynamic-delete`（纯文本动态）与单 P 字幕读取，**根本没有视频投稿上传命令**。
  2. `douyin-open-cli`（官方 Go 版 `v1.0.12`）仅暴露 `auth`、`video list/text/parse`、`user favorites` 四个只读接口，**尚未开放视频发布写命令**。
  3. `https://downsub.com/` 全站受 Cloudflare Managed Challenge 保护，后台 HTTP 请求直接返回 `HTTP 403`，且无公开 API。
- **3. 方案讨论**：基于实测结果重新设计三端架构（沉淀为 `ADR-0009` 与 `ADR-0010`）：B 站视频投稿改用社区成熟纯 Rust 单文件工具 `biliup`（`bilibili-cli` 仅负责纯文本动态与字幕兜底）；抖音先落地创作者中心人工衔接流（自动复制文案 + 定位本地视频 + 打开 `creator.douyin.com`）并预留官方 CLI 直传槽位；`downsub.com` 放弃后台抓取，改为浏览器一键跳转 + 扩展 `chrome.storage.session` 15 分钟定向接管会话收回 `.srt`/`.vtt` 文件。
- **4. 解决与验证**：上述架构在 Tickets 01–10 全部实现，通过 Fake CLI 运行器、模拟 403 字幕服务与扩展定向接管测试全绿验证（`62a712c`、`1ac55ed`）。注：未用真实线上 B 站/抖音账号执行真实线上投稿。
- **预防措施**：规划任何第三方 CLI 集成或外部站点爬取前，必须先实测目标工具当前版本的真实命令表与目标站点的反爬/Cloudflare 状态，绝不能凭产品名称或路线图宣传假设写接口存在。
- 📎 摘录：[evidence.gz](./evidence.gz) → DEPLOY-04
