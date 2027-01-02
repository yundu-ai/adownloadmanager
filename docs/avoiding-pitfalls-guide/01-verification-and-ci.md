# 01 · 验证、测试隔离与 CI 门禁

> 覆盖静态检查脚本失效、跨平台 CI 测试环境污染、生成类型产物依赖与本地代理干扰回环测试。

---

### VER-01 · `oxlint --fix` 写进 CI `lint` 脚本掩盖报错，43 个未格式化文件漏网

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` claude-code:2a91ad6c-bb90-404b-a8a6-9e5793914912 (orig L4-174, 2026-12-14)

- **1. 现象**：GitHub Actions `CI Web` 在 `pnpm run format:check` 失败，日志报错 `Format issues found in above 43 files. Run without '--check' to fix.`。用户反馈脚本未遵循 Oxc 官方文档写法。
- **2. 排查过程**：检查根 `package.json`、`apps/web/package.json` 与 `.github/workflows/ci-web.yml` 后发现两个叠加问题：第一，原 `lint` 脚本写的是 `oxlint --fix`，CI 跑检查时自动就地改写了源码并退出 0，3 条 `prefer-function-declaration` 报错被长期吞掉；第二，`format:check` 仅传参扫描 `apps packages`，漏掉 `crates/ui/adm-ui/assets/*.css`、`packaging/**/*.html` 以及 43 个从未格式化过的 web 文件。改用 `oxlint --fix` 清理存量报错时，自动修复把 `apps/web/src/pages/home/sections/pipeline-statement.tsx:112` 的箭头函数改成了 `function` 声明，连带破坏了 TypeScript 对 `root` 的非空收窄。
- **3. 方案讨论**：候选方案是在 CI 步骤里手写覆盖参数；最终采纳按 Oxc 官方文档收敛脚本，根 `package.json` 固定暴露 `lint`（纯只读 `oxlint`）、`lint:fix`、`fmt`、`fmt:check`，扫描边界统一交由 `.oxfmtrc.json` / `.oxlintrc.json` 的 `ignorePatterns` 管理，并删除 `apps/web/package.json` 重复脚本。
- **4. 解决与验证**：修改根 `package.json`、`.oxfmtrc.json` 与 `.github/workflows/ci-web.yml`，手动为 `pipeline-statement.tsx:112` 补上类型收窄并格式化 54 个文件。实测 `pnpm run lint`（0 errors，存量 111 warnings 未开启 `--deny-warnings`）、`pnpm run fmt:check`、`tsc`、`vitest` 与 `cargo check -p adm-ui` 全绿，提交于 `011669b`（后并入 `8436c5c`）。
- **预防措施**：CI 门禁脚本严禁带 `--fix` 或自动写回参数；`lint` / `fmt:check` 只做只读校验，自动修复始终独立命名为 `lint:fix` / `fmt`；执行自动修复后必须立即复跑 `tsc --noEmit`。
- 📎 摘录：[evidence.gz](./evidence.gz) → VER-01

---

### VER-02 · Linux CI 缺少 `wasm32-wasip2` 目标，修通后暴露 `gsettings` 污染便携模式隔离 `HOME`

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` dsh:session-9361fb91-0ed8-4f81-9177-2aa1c0d9cd08 (orig L80-869, 2026-12-13)

- **1. 现象**：`CI Rust` 连续失败。第一轮 6 个 Wasm WIT 集成测试在 `crates/adm-daemon/tests/integration/plugins/mod.rs:106` 报 `building examples/wasm-plugin-example for wasm32-wasip2 failed` 与 `error[E0463]: can't find crate for 'std'`。修好目标平台后，Linux CI 又暴露出 2 个便携模式 E2E 测试失败：`portable_data_dir_e2e_isolates_files_runs_download_and_persists_across_restart` 与 `portable_flag_e2e_auto_creates_data_subdir_without_data_dir_flag`（原断言只报 `left: 3 / right: 0`）。
- **2. 排查过程**：先查 `gh run view --log-failed`，确认 `.github/workflows/ci-rust.yml` 安装 Rust 工具链时漏配 `targets: wasm32-wasip2`。补齐目标后，原先被提前失败掩盖的 Linux 便携模式测试浮现；由于原断言未打印泄漏列表，Agent 先推送诊断分支打印出真实泄漏条目：`["xdg_runtime", "xdg_runtime/dconf", "xdg_runtime/dconf/user"]`。据此排除 ADM 自身写盘，定位到 `adm-daemon` 的 Linux 系统代理探测调用了 `gsettings`，dconf 后端顺手在 `$XDG_RUNTIME_DIR` 下创建了用户数据库。
- **3. 方案讨论**：候选方案是在断言中把 `xdg_runtime/dconf` 加入白名单，但这会削弱“零系统目录写入”的契约检验；最终采纳在便携模式子进程测试环境中注入 `GSETTINGS_BACKEND=memory`，彻底阻止 dconf 落盘，并永久保留失败时打印泄漏路径的断言信息。
- **4. 解决与验证**：在 `.github/workflows/ci-rust.yml` 添加 `targets: wasm32-wasip2`（`c8dcb9c`），在 `portable_update.rs` 注入 `GSETTINGS_BACKEND=memory` 并输出泄漏路径（`4ba2527`）。GitHub Actions `CI Rust` 运行 `49083297559` 全绿通过。
- **预防措施**：凡集成测试在运行期调用 `cargo build --target <triple>`，必须在 CI 工具链步骤显式声明该 `targets`；Linux 隔离 `HOME` / `XDG_*` 测试遇到 GLib/GTK/gsettings 探测时固定设置 `GSETTINGS_BACKEND=memory`，断言失败必须输出实际多余路径集合。
- 📎 摘录：[evidence.gz](./evidence.gz) → VER-02

---

### VER-03 · `pnpm typecheck` 在干净环境必报 5 个 Workers 类型错误，隐式依赖 `vite build`

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` dsh:session-24164821-9fef-4290-9b18-fb2dbde440b2 (orig L18-236, 2026-12-13)

- **1. 现象**：用户在干净工作区运行 `pnpm typecheck`，`apps/web` 直接失败并报 5 个错误：`TS2307: Cannot find module 'cloudflare:workers'`、`TS2304: Cannot find name 'Env'`、`TS2304: Cannot find name 'R2Bucket'`、`TS7006` 隐式 `any` 以及 `packages/db/src/client.ts:5` 的 `TS2552: Cannot find name 'D1Database'`。
- **2. 排查过程**：核查 `apps/web/tsconfig.json` 与 `.gitignore` 发现：`tsconfig.json` 的 `include` 引用了 `.cloudflare/types/index.d.ts`，但 `.cloudflare` 被 gitignore，且只有 `@cloudflare/vite-plugin` 在 `vite build` 时会顺带生成该文件；单独跑 `tsc --noEmit` 不会生成。同时 `apps/web/package.json` 的 `cf-typegen` 脚本仍停留在迁移前的 `wrangler types`，产出路径与新 `cf` CLI 不匹配。
- **3. 方案讨论**：候选方案是把 654 KB 的 `.cloudflare/types/index.d.ts` 提交进 Git，容易与 `cloudflare.config.ts` 发生漂移；最终采纳在 `typecheck` 脚本前置纯本地执行的 `cf workers types`，并同步修正 `cf-typegen`。
- **4. 解决与验证**：将 `apps/web/package.json` 改为 `"cf-typegen": "cf workers types"` 与 `"typecheck": "cf workers types && tsc --noEmit"`。实测删除 `apps/web/.cloudflare/types` 后直接执行 `pnpm typecheck`、以及 `cf workers types -m production && tsc --noEmit` 均以退出码 0 通过（纯本地解析配置，CI 无需凭证），同时 `pnpm test` 5/5 通过。
- **预防措施**：凡 `tsconfig.json` 依赖被 gitignore 的代码生成类型文件，必须把对应的本地 typegen 命令串联进 `typecheck` 脚本入口，并用“先删生成目录再跑 `typecheck`”作为验收步骤。
- 📎 摘录：[evidence.gz](./evidence.gz) → VER-03

---

### VER-04 · 本机系统代理拦截回环测试返回 502，以及单测移入子目录后相对路径少退一级

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a27756-03f5-7780-9dec-e7aa0ae43ec8 (orig L525-558, 2026-12-15) · claude-code:2a91ad6c-bb90-404b-a8a6-9e5793914912 (orig L470-526, 2026-12-14)

- **1. 现象**：两条本地门禁陷阱先后导致 `cargo xtask gate` 失败：① 在开启系统代理的 macOS 开发机上直接跑 `cargo xtask gate`，2 条访问本地模拟服务器 `127.0.0.1` 的 `adm-daemon` 插件测试被本机代理劫持并返回 HTTP 502；② `apps/extension/media/capture_engine.test.mjs` 在目录重构（`d1417f3`）迁入 `media/` 子目录后在 `CI Extension` 与本地门禁中失败。
- **2. 排查过程**：对代理 502 问题，排查日志发现测试进程继承了宿主机代理环境变量，导致回环流量先走代理；设置 `NO_PROXY="127.0.0.1,localhost" no_proxy="127.0.0.1,localhost"` 后故障立即消失。对扩展测试失败，读取 `capture_engine.test.mjs:16` 发现文件迁入 `apps/extension/media/` 后，`repoRoot` 仍只向上退了一级目录（`..`），未退两级到仓库根，导致读取 `manifest.json` 路径错误。
- **3. 方案讨论**：回环测试层面，当前在运行命令前显式设置 `NO_PROXY` 绕过（后续仍建议在测试夹具或 `xtask` 内部默认注入 `NO_PROXY`）；扩展路径层面，修正 `capture_engine.test.mjs` 的 `repoRoot` 相对层级计算。
- **4. 解决与验证**：修正 `capture_engine.test.mjs` 后 `apps/extension` 全部 62 项测试通过（后续扩至 70 项）；在 `NO_PROXY="127.0.0.1,localhost" no_proxy="127.0.0.1,localhost"` 下运行 `cargo xtask gate`，Rust、Web、Extension 三组门禁全部通过（提交 `1b7b981`）。注：`xtask` 自身尚未内置强制 `NO_PROXY`，在有全局代理的终端中仍需显式传入。
- **预防措施**：迁移测试文件到子目录后必须立即运行 `cargo xtask gate` 或对应测试套件校验相对路径；在开启全局代理的宿主机执行本地回环 E2E 测试时，务必携带 `NO_PROXY="127.0.0.1,localhost"`（或在测试构建 `reqwest::Client` 时启用 `.no_proxy()`）。
- 📎 摘录：[evidence.gz](./evidence.gz) → VER-04

---

### VER-05 · 全仓迁移 Tailwind CSS v4 触发 `pnpm` 构建脚本拦截、格式化漂移与 Rust CSS 字符串断言失败

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a28216-23c8-7790-927e-bdd1a1e139be (orig L65-205, 2026-12-17)

- **1. 现象**：将 `adm-ui`、`apps/desktop`、`apps/mobile`、`apps/ohos`、`apps/extension` 统一迁移至 Tailwind CSS v4 时连踩三坑：① 安装 `@tailwindcss/cli` 报 `ERR_PNPM_IGNORED_BUILDS`（拦截 `@parcel/watcher@2.6.0`）；② 刚运行 `node scripts/sync-tailwind.mjs` 生成产物，紧接着跑 `--check` 与 `oxfmt --check` 报 4 个产物 `DRIFT` 与 13 个文件格式不符；③ Rust 测试中 `adm-desktop` 的 `ssr_renders_three_pane_shell_tokens_quota_gauge_queues_and_task_rows` 与 `adm-ohos` 的 `c_abi_bridge_boots_dispatches_ipc_and_exports_workbench_css` 断言失败（`assertion failed: css_str.contains("oklch(91% .135 128)")`）。
- **2. 排查过程**：逐项核查发现：① pnpm 默认禁止未审批原生依赖的构建脚本；② `sync-tailwind.mjs` 产出的压缩 CSS 被 `oxfmt` 纳入扫描范围，格式化改写后立刻与 `--check` 预期字节失配；③ Tailwind CSS v4 编译器会将 `oklch(91% .135 128)` 规范化输出为 `oklch(0.91 0.135 128)`，同时手写语义类名删除后，旧 SSR 测试仍在断言旧类名与旧颜色字面量。
- **3. 方案讨论**：放弃让 `oxfmt` 格式化生成的 `tailwind.css`，改为在 `.oxfmtrc.json` 明确忽略各端生成的 Tailwind 产物，由 `pnpm run styles:check`（接入 `xtask/src/gate.rs`）单独守卫产物同步性；同时将 Rust 端 CSS 测试断言对齐 Tailwind v4 规范化输出。
- **4. 解决与验证**：更新 `.oxfmtrc.json`、`xtask/src/gate.rs` 与 `apps/ohos/src/lib.rs` / `apps/desktop/src/app_tests.rs`。最终验证 `pnpm run styles:check`、`pnpm run fmt:check`、`pnpm run lint`、`cargo check --workspace`、零 JIT 特性矩阵以及 `adm-desktop`（89/89）、`adm-ui`（2/2）、`adm-mobile`（1/1）、`adm-ohos`（1/1）、扩展（83/83）全绿，提交于 `106568e`（后整合为 `ca214de`）。
- **预防措施**：所有由脚本确定性生成的构建产物（如 `tailwind.css`、generated schemas）必须加入 formatter 忽略名单，改由专用 `--check` 门禁守护字节一致性；Rust 端修改内嵌 CSS 源码后必须同步运行 `pnpm run styles:sync` 再跑 `cargo test`。
- 📎 摘录：[evidence.gz](./evidence.gz) → VER-05
