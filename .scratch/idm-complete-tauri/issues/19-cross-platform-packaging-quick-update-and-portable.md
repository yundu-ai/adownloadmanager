# 19: 三端安装包构建、GitHub Releases Quick Update 与便携模式端到端验证

**What to build:** 打通 Windows、macOS、Linux 三端正式安装包打包流程（集成 `adm-daemon` 与 `adm-native-host` 伴生二进制），落地基于 GitHub Releases 的 Quick Update 自动/手动版本检查与保留配置升级，并对便携模式进行全链路验证。

**Blocked by:** 01: 后端隐患清零、便携模式数据目录与 Schema/IPC 契约底座, 18: 全量设置中心、分事件提示音/杀软预设与桌面端端到端验收

**Status:** ready-for-agent

- [ ] 配置 Tauri v2 三端打包清单与伴生二进制（`adm-daemon`、`adm-native-host`）集成，支持产出 Windows 安装包（支持 `/S` 静默安装的 NSIS/MSI）、macOS DMG 与 Linux AppImage/DEB
- [ ] 落地 Quick Update：支持每周定时自动检查与设置页手动检查 GitHub Releases 新版本，展示更新日志并支持一键下载安装更新，升级后完整保留原数据库、任务列表与全部配置
- [ ] 端到端验证便携模式：通过放置 `portable.flag` 或传入 `--data-dir` 启动桌面端与守护进程，确认数据库、配置、Token 与日志均严格落盘在目标相对目录而不污染系统用户目录
- [ ] 在当前开发平台上实际运行打包构建与升级逻辑模拟验证，确认产物完整可启动且无缺失资源
