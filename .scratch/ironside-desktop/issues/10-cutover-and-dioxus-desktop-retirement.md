# 10: 全量对等验收、正式切换与 Dioxus 桌面壳下线

**What to build:** 完成绞杀者迁移的最终切换阶段（ADR-0014）。在全部 8 个业务领域均通过 `UiTestHarness` 行为测试与跨平台手动验收清单、且 Ironside 对应能力缺口全部正式发版后，清理迁移分支上的所有临时 `[patch]`，将桌面端正式包名/可执行文件名、打包配置（`packaging/`）、CI 门禁与开发脚本切换为 Ironside 桌面壳，并正式移除旧 Dioxus 桌面壳 `apps/desktop`（完整保留 `apps/mobile`、`apps/ohos` 与 `crates/ui/adm-ui`）。

**Blocked by:** 01, 02, 03, 04, 05, 06, 07, 08, 09

**Status:** ready-for-agent

- [ ] 升级 ADM 根 `Cargo.toml` 中全部 Ironside 依赖至正式发布的版本（tag / crates.io 版本），确认 `Cargo.toml` 不含任何本地 `[patch]` 段落，满足 `main` 分支依赖纪律
- [ ] 核验 `UiTestHarness` 行为测试矩阵完整覆盖原 Dioxus `apps/desktop` 全部核心行为场景（主题与中英文、任务表与 Workbench、全部弹窗、12 页设置、调度与配额、详情抽屉、站点抓取、创作发布与扫码登录、4 类独立子窗口），且 `cargo test --workspace` 全绿
- [ ] 执行跨平台（macOS / Windows / Linux）手动验收清单：单实例唤起、便携模式（`--data-dir` / `ADM_DATA_DIR` / `portable.flag`）、系统托盘与关闭隐藏、浏览器扩展捕获联动、文件/URL 拖放、悬浮拖放篮与多窗口、高 DPI 与系统深浅色切换、自动更新检查
- [ ] 将 `apps/desktop-ironside` 正式切为桌面端主二进制 `adm-desktop`（调整目录/包名或 workspace 映射），同步更新 `packaging/`、`xtask/`、`scripts/`、`.github/workflows/` 与 `README.md` 中的构建、打包与运行命令
- [ ] 删除旧 Dioxus 桌面端代码与前端 Tailwind 桌面构建残留（`apps/desktop`），同时验证 `apps/mobile`、`apps/ohos`、`crates/ui/adm-ui` 及浏览器扩展的构建与测试零回归
- [ ] 更新 `docs/adr/0014-strangler-migration-desktop-to-ironside.md` 落地状态（如需清理已完全取代的 ADR-0011 桌面条目，按 ADR 规范处理并保留移动/鸿蒙在 ADR-0013 的边界）
