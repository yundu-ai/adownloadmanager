# 03: 浏览器扩展多源声明式 Capture Rule 引擎、活跃媒体作用域与实时富化回填

**What to build:** 升级浏览器扩展为严格遵循 Manifest V3 CSP 约束的纯声明式 **Capture Rule** 采集与实时富化客户端。扩展从 `adm-daemon` 接收热推送的编译版 **Capture Rule**（同时完整兼容历史 **Site Rule**），在面对包含多条预加载视频的现代 SPA 站点（如推荐流或弹窗播放）时，能围绕当前活跃播放的媒体容器按优先级多源降级采集命名字段（作用域 DOM 选择器、主世界只读全局对象路径与非破坏式网络响应 JSON 抽取），并将采集快照连同候选 **Media Stream** 与 **Subtitle Track** 发送至守护进程执行 `on_capture_enrich`，随后将插件返回的规范化文件名、展示标签与筛选/重排后的候选项实时回填到 Shadow DOM 悬浮下载条、Popup 与 **Download Offer** 提交载荷中。

**Blocked by:** 01: 插件清单 Schema（Draft 2020-12）、双源发现、权限状态持久化与 IPC 管理闭环, 02: JavaScript 沙箱运行时（boa_engine）、多插件优先级管线与 on_capture_enrich 实时富化

**Status:** ready-for-agent

- [ ] 扩展仅解释执行纯声明式 JSON **Capture Rule**，零 `eval` / `new Function` / 动态脚本注入，在 Chromium 与 Firefox MV3 产物构建后均保持默认 CSP 合规；原有历史 **Site Rule** 的标题、媒体与字幕规则零退化
- [ ] 支持 `active_media_scope` 活跃媒体容器作用域定位与多源命名字段 `fields` 采集降级链：优先在当前活跃媒体元素匹配的容器内按序尝试 DOM 选择器，支持回退全页选择器、页面主世界只读全局对象路径（含声明式 URL 解码与 JSON 反序列化）以及现有非破坏式响应旁路的 JSON 抽取与关联键上报
- [ ] 扩展在检测到媒体或字幕后将结构化页面快照与候选项提交守护进程 `on_capture_enrich`，收到结果后即时更新悬浮下载条与 Popup 显示的规范化文件名、附加元信息标签及筛选/重排后的条目；当守护进程不可达或富化超时时平滑回退扩展原有默认标题与命名逻辑
- [ ] 延续 ADR-0006 与 ADR-0010 边界：DRM 加密视频继续在悬浮条灰显提示且绝不允许插件将其改写为可下载流，同时保持纯字幕与 DRM 页公开 **Subtitle Track** 下载入口可用
- [ ] 通过扩展 Node 自动化测试覆盖单视频详情页、推荐流多卡片并存与弹窗场景的活跃容器精准采集、多源降级链、历史 **Site Rule** 兼容，以及富化结果回填悬浮条模型与 **Download Offer** 载荷的完整行为
