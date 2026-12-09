# 18: Batch Pattern 通配符批量生成与 .txt/.ef2 导入导出

**What to build:** 补齐高频批量下载与迁移工具：提供 **Batch Pattern** 批量下载弹窗，支持用数字区间（如 `[001-100]` 带前导零步长）和字母区间（如 `[a-z]`）即时预览展开为多个 **Download Task** 一键入队；同时支持 `.txt` 纯链接列表和 IDM 标准 `.ef2` 格式（含 URL、Referer、Cookie、用户名密码与描述）的批量导入与导出。

**Blocked by:** 05: 主 Queue 并发控制与 Queued 排队自动接棒, 07: 三端系统托盘常驻、原生目录框与主列表右键完整操作

**Status:** ready-for-agent

- [ ] 新增 **Batch Pattern** 弹窗，支持单/多组数字区间（含前导零宽度与步长）和字母区间通配符实时预览展开条目，选定目标 **Category** 与 **Queue** 后一键批量创建任务
- [ ] 支持导入纯文本 `.txt` URL 列表与 IDM `.ef2` 格式文件（解析 URL、Referer、Cookie、User-Agent、描述等元数据），并在导入前预览勾选
- [ ] 支持将当前选中任务、指定 **Queue** 或全部任务导出为 `.txt` 或 `.ef2` 文件
- [ ] 自动化测试覆盖 **Batch Pattern** 边界展开（前导零、倒序/非法语法报错、大批量上限保护）以及 `.ef2` 与 `.txt` 导入导出往返保真
