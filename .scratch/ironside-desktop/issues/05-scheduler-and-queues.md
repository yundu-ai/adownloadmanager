# 05: 调度中心（Download Queue、Sync Queue 与 Download Quota）移植

**What to build:** 在 `apps/desktop-ironside` 中完整移植 `apps/desktop/src/components/scheduler/` 调度工作台，覆盖左侧队列列表（**Download Queue** 与 **Sync Queue**）、队列文件排序与管理标签页、定时窗口与完成动作配置标签页以及 **Download Quota** 流量配额面板，并与既有 `PowerCountdownModal` 联动。

**Blocked by:** 01, 02, 03

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 移植 `QueueList` 左侧面板：区分展示 **Download Queue** 与 **Sync Queue**，显示队列运行状态、任务数与定时标记，支持新建、重命名、删除、手动启停队列
- [x] 移植 `FilesTab`：展示选中队列内的有序 **Download Task** 列表，支持上移/下移/置顶/置底调整执行顺序、移出队列以及在队列间移动任务
- [x] 移植 `ScheduleTab`：配置最大同时下载数、定时开始/停止时间窗口与星期周期、**Sync Queue** 轮询检查周期，以及队列全部完成后的系统动作（无动作 / 挂起 / 休眠 / 关机 / 退出应用）
- [x] 移植 `QuotaPanel`：配置 **Download Quota** 开关、时间窗口与流量上限，展示当前周期已用流量、剩余额度与因配额挂起（`QuotaPaused`）的任务状态，并支持立即重置/调整配额
- [x] 编写 `UiTestHarness` 行为测试：验证新建与切换 **Download Queue** / **Sync Queue**、调整队列内任务顺序、修改定时窗口与完成动作、更新 **Download Quota** 设置并断言对应 `MessageBody` 发送正确
- [ ] 手动验收：桌面创建队列、调整任务顺序、开启定时与流量配额限制并确认与 `adm-daemon` 状态双向同步
