# 07: 资源嗅探与站点抓取（Grabber Project）移植

**What to build:** 在 `apps/desktop-ironside` 中完整移植 `apps/desktop/src/components/grabber/` 与侧栏 `components/shell/grabber_nav.rs` 的全部站点抓取与资源探索工作流。覆盖 4 步新建/编辑向导（起始页与模板预设、保存目录与队列、探索深度与域名范围、过滤器与计划任务）、侧栏 **Grabber Project** 列表与右键菜单、抓取控制栏与统计指标，以及树形（Tree）、平铺（Flat）和缩略图网格（Thumbnails）三种结果视图，支持筛选勾选并批量转为 **Download Task** 入队或执行离线镜像终结。

**Blocked by:** 01, 02, `ironside/.scratch/adm-desktop-migration/issues/01-bitmap-decode-and-texture-sync.md`（缩略图网格的真实 PNG/JPEG 位图显示；向导、树视图、平铺视图及缩略图占位降级可先行实现）

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 移植侧栏 `GrabberNav` 与项目右键菜单（运行/停止、编辑向导、计划任务、删除），支持从任意页面一键新建或切换 **Grabber Project**
- [x] 移植 4 步 `GrabberWizard`（`step_start`、`step_scope`、`step_filters`、`step_save`）：包含内置模板预设（全图片 / 全媒体 / 文档 / 离线镜像）与自定义模板加载、浏览器 Cookie 同步标记、起始 URL 与 **Site Login** 关联、探索深度/外链深度/并发/延迟参数、扩展名与通配过滤器、保存目录/目录镜像模式/目标队列以及定时抓取计划
- [x] 移植 `GrabberResults` 顶部控制栏与工具栏：实时抓取状态、已爬页数/已发现资源数/已选数统计、停止/重跑/返回向导/离线镜像收尾（`FinalizeGrabberMirror`）按钮，以及资源类型过滤芯片（全部 / 图片 / 媒体 / 文档 / 网页）与搜索框
- [x] 移植三种结果视图：`GrabberTreeView`（可展开/收起的路径目录树与父级联勾选）、`GrabberFlatView`（可排序虚拟化资源表格）与 `GrabberThumbnailGrid`（使用 Ironside 位图解码与纹理同步加载图片资源缩略图，加载失败或非图片资源降级为 SVG 图标占位卡）
- [x] 移植批量入队动作：将勾选的资源通过 `MessageBody::EnqueueGrabberResources` 转为 **Download Task** 并刷新任务列表
- [x] 编写 `UiTestHarness` 行为测试：覆盖 4 步向导中英文切换与表单校验、模板预设套用、Tree/Flat/Thumbnails 三视图切换、类型芯片与搜索过滤、右键菜单操作以及批量入队/镜像终结 `MessageBody` 断言
- [ ] 手动验收：桌面运行静态站抓取项目，验证向导创建、实时资源更新、三视图切换（含图片缩略图与失败占位降级）以及勾选入队下载
