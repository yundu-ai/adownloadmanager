# 19: 三端安装包构建、GitHub Releases Quick Update 与便携模式端到端验证（Dioxus）

**What to build:** 打通 Windows、macOS、Linux 三端正式安装包打包流程（统一构建 `adm-desktop`、`adm-daemon` 与 `adm-native-host` 三件套纯 Rust 二进制），落地基于 GitHub Releases API 的 Quick Update 自动/手动版本检查与保留配置升级，并对便携模式进行全链路验证。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座, 18: 全量设置中心、分事件提示音/杀软预设与桌面端端到端验收（Dioxus）

**Status:** ready-for-agent

- [ ] 配置纯 Rust 三端打包清单与构建脚本（Dioxus `Dioxus.toml` / 跨平台打包工作流），统一封装 `adm-desktop`、`adm-daemon` 与 `adm-native-host`，支持产出 Windows 安装包（含 `/S` 静默安装的 NSIS/MSI）、macOS `.app`/DMG 与 Linux AppImage/DEB
- [ ] 落地 Quick Update（`crates/adm-desktop` + `adm-daemon` / `adm-platform`）：支持每周定时自动检查与设置页手动检查 GitHub Releases 新版本、比较语义化版本号、展示更新日志并一键下载/打开或安装更新，升级后完整保留原数据库、任务列表与全部配置
- [ ] 端到端验证便携模式：通过放置 `portable.flag` 或传入 `--data-dir` 启动 `adm-desktop` 与 `adm-daemon`，确认数据库、配置、Token 与日志均严格落盘在目标相对目录而不污染系统用户目录
- [ ] 在当前开发平台上实际运行发布构建与更新检查逻辑模拟验证，确认二进制产物完整可启动且无缺失资源
