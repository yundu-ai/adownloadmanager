# 20: 正式移除旧 adm-gui 与废弃 Tauri 目录并完成全仓清理与最终回归验证

**What to build:** 在新 Dioxus 0.7 纯 Rust 桌面端（`crates/adm-desktop`）、5 浏览器扩展与守护进程全量通过功能与打包验收后，正式移除旧 `crates/adm-gui` 与已废弃的 Tauri 过渡目录 `apps/desktop`，清理过时脚本与说明文档，运行全仓自动化测试与双轴代码审查并修复全部问题。

**Blocked by:** 12: 划词选区浮标、批量选择器增强、POST/Address Refresh 加固与抓取 Cookie 一键同步, 18: 全量设置中心、分事件提示音/杀软预设与桌面端端到端验收（Dioxus）, 19: 三端安装包构建、GitHub Releases Quick Update 与便携模式端到端验证（Dioxus）

**Status:** ready-for-agent

- [ ] 正式移除旧 `crates/adm-gui` crate 与已废弃的 Tauri 过渡目录 `apps/desktop` 及其在根工作区与 `.gitignore` 中的引用，核查并清理不再被任何模块引用的残余依赖（如 `eframe`）
- [ ] 更新仓库根目录说明与架构引用，使启动、开发、测试与打包说明全面指向全新的 Dioxus 0.7 桌面端（`adm-desktop`）与 `adm-daemon`
- [ ] 运行全仓 Rust 测试（`cargo test --workspace`）与浏览器扩展测试和双目标构建（`node extension/build.mjs && node --test extension/*.test.mjs`），全部通过零报错
- [ ] 执行对照项目标准（含 500 行单文件上限与禁止路径前缀重复）与 Spec 的全面代码审查，完成全部审查问题修复并复跑全量测试绿灯
