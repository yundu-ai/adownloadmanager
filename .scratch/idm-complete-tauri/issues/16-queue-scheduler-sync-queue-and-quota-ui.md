# 16: 队列调度器（Download Queue / Sync Queue）与 Download Quota 管理界面（Dioxus）

**What to build:** 在 `crates/adm-desktop/` 中打造直观清晰的队列计划调度器与流量配额管理界面，支持管理多条 **Download Queue** 与 **Sync Queue**、拖拽编排队列任务顺序与全部定时/重试/唤醒/电源动作，并实时呈现与管控滑动窗口 **Download Quota**。

**Blocked by:** 07: Download Queue 失败重试、Sync Queue 周期同步与电源唤醒增强, 08: 滑动窗口 Download Quota、Offer 后台预拉取、安全扫描预设与 CLI 增强, 13: Dioxus 0.7 Desktop 骨架、Rust IPC 响应状态层与现代三段式主界面

**Status:** ready-for-agent

- [ ] 队列调度视图支持创建、重命名、删除与启停任意数量的 **Download Queue** 与 **Sync Queue**（图标与状态标签清晰区分下载队列、同步队列与已排程队列）
- [ ] 支持为每条队列配置并发上限、定时启动/停止时间、按星期循环或一次性具体日期、启动 ADM 时自动开跑、失败重试间隔与最大次数、**Sync Queue** 同步周期与单任务强制重下选项、完成后运行脚本或电源动作（含关机强杀开关与可取消倒计时弹窗）以及系统唤醒定时器配置（macOS/Linux 展示清晰权限提示）
- [ ] 支持拖拽与按钮重排队列内任务顺序、主列表跨队列拖拽分配任务，并严格阻止将已完成任务拖入普通 **Download Queue**（允许拖入 **Sync Queue**）
- [ ] 提供全局 **Download Quota** 滑动时间窗口配置界面与导航栏实时用量迷你仪表，清晰展示已用流量、剩余额度、窗口重置倒计时以及当前处于 `QuotaPaused` 状态的任务清单与一键忽略配额恢复
