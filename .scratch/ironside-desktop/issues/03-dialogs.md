# 03: 业务弹窗体系与关机倒计时模态框移植

**What to build:** 在 `apps/desktop-ironside` 中完整移植 `apps/desktop/src/components/dialogs/` 下的全部业务模态弹窗以及 `PowerCountdownModal`（`components/scheduler/power_modal.rs`），统一接入中央 `DialogHost` 浮层调度、模态点击拦截、`Escape` 关闭与焦点管理，替换试点壳中的简化新建下载弹窗。

**Blocked by:** 01, 02

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 移植 `AddDownloadDialog`：URL 输入与粘贴提取、文件名、保存目录（`rfd` 目录选择）、**Category** 下拉、目标 **Download Queue** / **Sync Queue**、自定义 HTTP 请求头与鉴权、分片数与单任务 **Speed Limiter**、立即开始/加入队列选项
- [x] 移植 `AddMediaDialog` 与 `MediaProbe` 流程：输入页面或清单 URL 触发后端探测，展示可选 **Media Variant**（分辨率/码率/音视频轨）、**Subtitle Track**（含侧车/内嵌选项）、**Live Recording** 模式与安全上限设置并提交 **Media Stream** 下载任务
- [x] 移植 `TaskPropertiesDialog`：展示与编辑任务详情、来源页、自定义请求头、单任务限速以及面向失效链接的 **Address Refresh**（替换新链接与凭据并保留已下载 **Segment** / **Media Fragment** 无缝续传）
- [x] 移植 `ClipboardImportDialog`：解析剪贴板中的多条链接并支持勾选筛选、统一指定 **Category** / 目录后批量入队
- [x] 移植 `BatchIoDialog`（多标签页）：支持 **Batch Pattern** 通配模板（如 `[001-100]`、`[a-z]`）实时展开预览与批量提交，以及从文本/EF2/列表文件导入导出 **Download Task**
- [x] 移植 `BatchSaveDirDialog`、`DeleteTasksDialog`（含是否同时删除本地文件开关）、`DuplicateUrlModal`（处理 `pending_duplicates` 队列：覆盖/重命名/跳过/定位已有任务）与 `UpdateAvailableModal`（版本变更说明与跳转/忽略）
- [x] 移植 `PowerCountdownModal`：展示队列完成后的系统电源动作倒计时，支持按钮与 `Escape` 发送 `MessageBody::CancelPowerAction` 取消
- [x] 编写 `UiTestHarness` 行为测试：覆盖每个弹窗的打开、表单校验、提交发出的 `MessageBody` 契约、模态遮罩阻断底层点击以及 `Escape` 关闭（含 `PowerCountdownModal` 取消优先级）
- [ ] 手动验收：桌面验证中英文 IME 输入、粘贴长链接、目录/文件原生选择框、**Media Stream** 探测选轨与 **Batch Pattern** 展开提交
