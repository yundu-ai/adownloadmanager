//! Unified Cross-Platform Workbench Panel built with `ironside::rsx!`.

use std::rc::Rc;

use adm_ipc::{MessageBody, TaskStatusDto, is_active_task_status};
use ironside::prelude::*;

use crate::components::segment_strip::segment_strip_node;
use crate::components::task_queue::task_queue_node;
use crate::components::trace_terminal::{probe_command_bar_node, trace_terminal_card_node};
use crate::format::{
    derive_protocol_summary, derive_status_label, format_bytes, format_speed, is_done_status,
};
use crate::transport::TransportHandle;

pub struct WorkbenchPanel {
    pub app_label: String,
    pub endpoint_label: String,
    pub tasks: Vec<TaskStatusDto>,
    pub selected_id: Option<String>,
    pub total_speed_bps: u64,
    pub total_connections: usize,
    pub zh_cn: bool,
    pub show_chrome: bool,
    pub ipc: TransportHandle,
    pub on_select: Rc<dyn Fn(String)>,
    pub on_new_download: Rc<dyn Fn()>,
    pub on_delete_task: Option<Rc<dyn Fn(String)>>,
    pub inspector_open: bool,
    pub on_toggle_inspector: Option<Rc<dyn Fn()>>,
    pub detail_aside: Option<Rc<dyn Fn() -> WidgetNode>>,
}

impl Component for WorkbenchPanel {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let active_task = self
            .selected_id
            .as_deref()
            .and_then(|id| self.tasks.iter().find(|t| t.task_id == id))
            .or_else(|| self.tasks.first())
            .cloned();
        let effective_selected_id = active_task.as_ref().map(|t| t.task_id.as_str());

        let mut root_children = Vec::new();
        if self.show_chrome {
            let title = format!("{} · {}", self.app_label, self.endpoint_label);
            let telemetry = format!(
                "{} conn · {}",
                self.total_connections,
                format_speed(self.total_speed_bps)
            );
            root_children.push(rsx! {
                <Row panel p={10} items-center gap={10}>
                    <Text>{title}</Text>
                    <Spacer />
                    <Text text-color={current_theme_tokens().accent_primary}>{telemetry}</Text>
                </Row>
            });
        }

        if self.tasks.is_empty() {
            let on_new = Rc::clone(&self.on_new_download);
            let empty_title = if self.zh_cn {
                "当前队列没有下载任务"
            } else {
                "No downloads in active queue"
            };
            let empty_desc = if self.zh_cn {
                "点击新建下载，即可体验 8 路动态工作窃取与纯 Rust 媒体封装。"
            } else {
                "Start a new download to inspect 8-connection work-stealing and pure-Rust remuxing."
            };
            let empty_btn = if self.zh_cn {
                "+ 新建下载"
            } else {
                "+ New download"
            };
            root_children.push(rsx! {
                <Col p={24} gap={10} items-center>
                    <Text title_md>{empty_title}</Text>
                    <Text muted>{empty_desc}</Text>
                    <PrimaryButton on_click={move || on_new()}>{empty_btn}</PrimaryButton>
                </Col>
            });
        } else {
            let queue = task_queue_node(
                &self.tasks,
                effective_selected_id,
                self.zh_cn,
                Rc::clone(&self.on_select),
            );
            let mut split_children = vec![queue];

            if let Some(task) = active_task {
                let tid = task.task_id.clone();
                let is_active = is_active_task_status(&task.status);
                let is_done = is_done_status(&task.status);
                let size_str = task
                    .total_bytes
                    .map(format_bytes)
                    .unwrap_or_else(|| format_bytes(task.downloaded_bytes));
                let proto = derive_protocol_summary(&task);
                let status_lbl = derive_status_label(&task, self.zh_cn);
                let meta_line = format!("{size_str} · {proto} · {status_lbl}");

                let mut action_btns = Vec::new();
                if let Some(ref toggle) = self.on_toggle_inspector {
                    let cb = Rc::clone(toggle);
                    let lbl = if self.inspector_open {
                        if self.zh_cn { "收起详情" } else { "Hide details" }
                    } else if self.zh_cn {
                        "检查详情"
                    } else {
                        "Inspect"
                    };
                    action_btns.push(rsx! {
                        <Button on_click={move || cb()}>{lbl}</Button>
                    });
                }
                if let Some(ref delete_cb) = self.on_delete_task {
                    let cb = Rc::clone(delete_cb);
                    let tid_del = tid.clone();
                    let lbl = if self.zh_cn { "删除" } else { "Delete" };
                    action_btns.push(rsx! {
                        <Button on_click={move || cb(tid_del.clone())}>{lbl}</Button>
                    });
                }
                if is_done {
                    let ipc_open = self.ipc.clone();
                    let tid_open = tid.clone();
                    let lbl = if self.zh_cn {
                        "打开 / 分享"
                    } else {
                        "Open / Share"
                    };
                    action_btns.push(rsx! {
                        <PrimaryButton on_click={move || {
                            ipc_open.send(MessageBody::OpenTaskFile {
                                task_id: tid_open.clone(),
                            });
                        }}>{lbl}</PrimaryButton>
                    });
                } else {
                    let ipc_toggle = self.ipc.clone();
                    let tid_toggle = tid.clone();
                    let lbl = if is_active {
                        if self.zh_cn { "暂停" } else { "Pause" }
                    } else if self.zh_cn {
                        "继续"
                    } else {
                        "Resume"
                    };
                    action_btns.push(rsx! {
                        <Button on_click={move || {
                            let body = if is_active {
                                MessageBody::CancelTask {
                                    task_id: tid_toggle.clone(),
                                }
                            } else {
                                MessageBody::ResumeTask {
                                    task_id: tid_toggle.clone(),
                                }
                            };
                            ipc_toggle.send_and_refresh_tasks(body);
                        }}>{lbl}</Button>
                    });
                }
                let ipc_redl = self.ipc.clone();
                let tid_redl = tid.clone();
                let redl_lbl = if self.zh_cn {
                    "重置分段"
                } else {
                    "Reset segments"
                };
                action_btns.push(rsx! {
                    <Button on_click={move || {
                        ipc_redl.send_and_refresh_tasks(MessageBody::RedownloadTask {
                            task_id: tid_redl.clone(),
                        });
                    }}>{redl_lbl}</Button>
                });

                let probe = probe_command_bar_node(&task);
                let strip = segment_strip_node(&task, self.zh_cn);
                let trace = trace_terminal_card_node(&task, self.zh_cn);
                let aside_nodes: Vec<WidgetNode> = if self.inspector_open {
                    self.detail_aside
                        .as_ref()
                        .map(|f| vec![f()])
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };

                split_children.push(rsx! {
                    <Col p={16} gap={12}>
                        <Row items-center gap={12}>
                            <Col gap={2}>
                                <Text title_md>{task.filename.clone()}</Text>
                                <Text muted>{meta_line}</Text>
                            </Col>
                            <Spacer />
                            <Row items-center gap={8}>
                                {action_btns}
                            </Row>
                        </Row>
                        <Row gap={12}>
                            <Col gap={12}>
                                {probe}
                                {strip}
                                {trace}
                            </Col>
                            {aside_nodes}
                        </Row>
                    </Col>
                });
            }

            root_children.push(rsx! {
                <Row gap={0}>
                    {split_children}
                </Row>
            });
        }

        rsx! {
            <Col surface gap={0}>
                {root_children}
            </Col>
        }
    }
}
