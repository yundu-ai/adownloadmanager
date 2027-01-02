# 04: 设置中心（全部 12 个标签页与脏状态保存栏）移植

**What to build:** 在 `apps/desktop-ironside` 中完整移植 `apps/desktop/src/components/settings/` 设置中心，涵盖左侧导航与全部 12 个配置标签页（`General`、`Categories`、`Capture`、`Plugins`、`Subtitles`、`ExternalTools`、`Download`、`Sounds`、`Connection`、`Proxy`、`SiteLogins`、`Diagnostics`），保留基线/草稿脏状态追踪、外部 `SettingsSnapshot` / `SettingsUpdated` 同步以及底部粘性保存与重置栏。

**Blocked by:** 01, 03

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 移植 `SettingsCenter` 容器与脏状态机：维护 `baseline` / `draft` 及本地窗口偏好 `LocalWindowPrefs`（`show_complete_window`、`progress_start_minimized`），未修改时自动同步后端推送的 `SettingsSnapshot` / `SettingsUpdated`，有未保存修改时高亮底部保存栏并启用保存/重置按钮
- [x] 移植 `General`、`Download`、`Sounds` 标签页：语言（`en` / `zh_cn`）、主题（`Light` / `Dark` / `System`）、预设（高对比度等）、密度、强调色、关闭隐藏到托盘、开机自启/静默模式、默认保存目录、并发与分段参数、事件提示音开关与试听
- [x] 移植 `Categories` 与 `Capture` 标签页：**Category** 扩展名/资源类型/域名通配规则增删改查，浏览器捕获开关、剪贴板监听开关与传统 **Site Rule** 兼容管理及 JSON 导入
- [x] 移植 `Plugins` 标签页：展示内置与用户目录 **Plugin** 列表（来源、覆写标记、启停开关、诊断信息）、目录/Zip 导入与热重载、敏感能力（`network` / `fs` / `process` / `publish`）审批与撤销交互，以及基于 JSON Schema Draft 2020-12 动态渲染的插件配置表单与校验错误反馈
- [x] 移植 `Subtitles`、`ExternalTools`、`Connection`、`Proxy`、`SiteLogins`、`Diagnostics` 标签页：默认 **Subtitle Track** 语言与格式偏好、FFmpeg/外部工具路径检测与配置、全局 **Speed Limiter** 与重试参数、系统/手工代理配置与即时测试、**Site Login** 域名/路径前缀凭据增删改查，以及连接状态/便携路径/日志导出等诊断动作
- [x] 编写 `UiTestHarness` 行为测试：验证全部 12 个标签页切换渲染、脏状态判断与重置回滚、保存发出 `MessageBody::UpdateSettings` 并落盘 `prefs`、以及插件权限审批与 Schema 配置表单提交流程
- [ ] 手动验收：桌面逐页切换 12 个设置标签页，验证修改主题/语言/代理/**Site Login**/插件配置保存并重启后状态持久一致
