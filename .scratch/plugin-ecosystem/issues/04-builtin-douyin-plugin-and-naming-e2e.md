# 04: 官方内置抖音插件（builtin.douyin）与端到端智能命名闭环

**What to build:** 交付系统首个真实可用的官方第一方内置插件 `builtin.douyin`（JavaScript 形态，零敏感权限，开箱即用），彻底解决抖音页面标题无法作为合理下载文件名的问题。当用户在抖音单视频详情页、推荐流或 `modal_id` 弹窗捕获视频时，系统自动结合多源 **Capture Rule** 与抖音插件逻辑提取当前播放视频的真实作者昵称、视频简介与作品 ID，按可配置模板（默认 `{author} - {description}`）清洗非法字符、前导 `@`、冗余空白、站点后缀与可选 `#话题` 并按安全降级链产出干净的文件名，实时展示在悬浮条并贯通至 **Download Offer** 与 **Download Task** 成品文件，同时允许用户修改插件配置立即生效。

**Blocked by:** 02: JavaScript 沙箱运行时（boa_engine）、多插件优先级管线与 on_capture_enrich 实时富化, 03: 浏览器扩展多源声明式 Capture Rule 引擎、活跃媒体作用域与实时富化回填

**Status:** ready-for-agent

- [ ] 内置 `builtin.douyin` 插件声明零敏感权限、默认激活且完整通过 Draft 2020-12 清单 Schema 校验；其 **Capture Rule** 覆盖抖音主站及常见播放页结构，支持单视频页、推荐流活跃卡片与 `modal_id` 弹窗多源采集 `author`、`description` 与 `video_id`
- [ ] `on_capture_enrich` 实现完整清洗与降级链：清洗作者名前导 `@`、多行换行与冗余空白、抖音站点标题尾缀及跨平台非法文件名字符；作者与简介齐全时按模板（默认 `{author} - {description}`）输出，缺简介时回退 `{author} - {video_id}`，仅简介时输出 `{description}`，全缺失时清洗页面标题或返回空值交由系统默认命名
- [ ] `settings_schema`（Draft 2020-12）暴露命名模板、是否移除 `#话题` 标签、是否去除作者 `@` 前缀、最大文件名长度上限与是否附加作品 ID 后缀，修改配置保存后下一次捕获立即按新规则输出
- [ ] 在用户本地插件目录放置同 ID `builtin.douyin` 覆盖包后重载可无感覆盖官方内置逻辑，移除覆盖目录后自动恢复内置版本
- [ ] 通过扩展自动化测试与隔离守护进程端到端集成测试完整验证：抖音页面样本采集 -> 富化命名（含各类清洗、去 `#话题`、截断与缺失降级场景）-> **Download Offer** 确认与 **Download Task** 落地，以及配置热更新生效
