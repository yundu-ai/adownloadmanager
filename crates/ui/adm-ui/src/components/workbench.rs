//! Unified Cross-Platform Workbench Panel shared by Desktop (macOS/Windows/Linux),
//! Mobile (iOS/Android), and HarmonyOS NEXT.

use adm_ipc::{is_active_task_status, MessageBody, TaskStatusDto};
use dioxus::prelude::*;

use crate::components::segment_strip::SegmentStripPanel;
use crate::components::task_queue::TaskQueueColumn;
use crate::components::trace_terminal::{ProbeCommandBar, TraceTerminalCard};
use crate::format::{
    derive_protocol_summary, derive_status_label, format_bytes, format_speed, is_done_status,
};
use crate::transport::TransportHandle;

#[component]
pub fn WorkbenchPanel(
    app_label: String,
    endpoint_label: String,
    tasks: Vec<TaskStatusDto>,
    selected_id: Option<String>,
    search_query: String,
    total_speed_bps: u64,
    total_connections: usize,
    zh_cn: bool,
    mobile_detail_open: bool,
    show_chrome: bool,
    show_table_switch: bool,
    ipc: TransportHandle,
    on_select: EventHandler<String>,
    on_search: EventHandler<String>,
    on_mobile_back: EventHandler<()>,
    on_new_download: EventHandler<()>,
    on_open_inspector: Option<EventHandler<String>>,
    on_switch_to_table: Option<EventHandler<()>>,
) -> Element {
    let active_task = selected_id
        .as_deref()
        .and_then(|id| tasks.iter().find(|t| t.task_id == id))
        .or_else(|| tasks.first())
        .cloned();
    let effective_selected_id = active_task.as_ref().map(|t| t.task_id.clone());

    let stage_cls = if mobile_detail_open {
        "adm-wb-stage is-mobile-detail"
    } else {
        "adm-wb-stage"
    };
    let filter_ph = if zh_cn { "筛选任务" } else { "Filter tasks" };

    rsx! {
        section { class: "{stage_cls}", "data-testid": "adm-workbench-stage",
            if show_chrome {
                div { class: "adm-wb-chrome", "data-testid": "wb-chrome-bar",
                    span { class: "adm-wb-dots", "aria-hidden": "true",
                        i {}
                        i {}
                        i {}
                    }
                    span { class: "adm-wb-endpoint",
                        strong { "{app_label}" }
                        " · {endpoint_label}"
                    }
                    div { class: "adm-wb-chrome-right",
                        span { class: "adm-wb-telemetry-pill", "data-testid": "wb-telemetry-pill",
                            i { class: "adm-wb-live-dot", "aria-hidden": "true" }
                            "{total_connections} conn · {format_speed(total_speed_bps)}"
                        }
                        label { class: "adm-wb-filter-box",
                            input {
                                id: "adm-wb-filter-input",
                                class: "adm-wb-filter-input",
                                r#type: "text",
                                placeholder: "{filter_ph}",
                                value: "{search_query}",
                                oninput: move |evt| on_search.call(evt.value()),
                            }
                            kbd { class: "adm-wb-kbd", "/" }
                        }
                        if show_table_switch {
                            if let Some(ref switch_cb) = on_switch_to_table {
                                {
                                    let cb = *switch_cb;
                                    let lbl = if zh_cn { "表格视图" } else { "Table view" };
                                    rsx! {
                                        button {
                                            r#type: "button",
                                            class: "adm-wb-btn",
                                            "data-testid": "btn-switch-table-view",
                                            onclick: move |_| cb.call(()),
                                            "{lbl}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if tasks.is_empty() {
                div { class: "adm-wb-empty", "data-testid": "wb-empty-state",
                    h3 { class: "adm-wb-empty-title",
                        if zh_cn { "当前队列没有下载任务" } else { "No downloads in active queue" }
                    }
                    p {
                        if zh_cn {
                            "点击新建下载，即可体验 8 路动态工作窃取与纯 Rust 媒体封装。"
                        } else {
                            "Start a new download to inspect 8-connection work-stealing and pure-Rust remuxing."
                        }
                    }
                    button {
                        r#type: "button",
                        class: "adm-wb-btn is-primary",
                        "data-testid": "wb-btn-empty-new",
                        onclick: move |_| on_new_download.call(()),
                        if zh_cn { "+ 新建下载" } else { "+ New download" }
                    }
                }
            } else {
                div { class: "adm-wb-body",
                    TaskQueueColumn {
                        tasks: tasks.clone(),
                        selected_id: effective_selected_id,
                        zh_cn,
                        on_select,
                    }

                    if let Some(task) = active_task {
                        {
                            let tid = task.task_id.clone();
                            let tid_toggle = tid.clone();
                            let tid_open = tid.clone();
                            let tid_redl = tid.clone();
                            let tid_insp = tid.clone();
                            let is_active = is_active_task_status(&task.status);
                            let is_done = is_done_status(&task.status);
                            let size_str = task
                                .total_bytes
                                .map(format_bytes)
                                .unwrap_or_else(|| format_bytes(task.downloaded_bytes));
                            let proto = derive_protocol_summary(&task);
                            let status_lbl = derive_status_label(&task, zh_cn);
                            let ipc_toggle = ipc.clone();
                            let ipc_open = ipc.clone();
                            let ipc_redl = ipc.clone();

                            rsx! {
                                div { class: "adm-wb-inspector", "data-testid": "wb-inspector-pane",
                                    button {
                                        r#type: "button",
                                        class: "adm-wb-btn adm-mobile-back",
                                        "data-testid": "wb-mobile-back",
                                        onclick: move |_| on_mobile_back.call(()),
                                        if zh_cn { "← 返回队列" } else { "← Queue" }
                                    }

                                    div { class: "adm-wb-head-row",
                                        div { class: "adm-wb-title-col",
                                            div { class: "adm-wb-filename", title: "{task.filename}", "{task.filename}" }
                                            div { class: "adm-wb-subtitle",
                                                "{size_str} · {proto} · {status_lbl}"
                                            }
                                        }
                                        div { class: "adm-wb-actions",
                                            if let Some(ref open_insp) = on_open_inspector {
                                                {
                                                    let cb = *open_insp;
                                                    let lbl = if zh_cn { "检查详情" } else { "Inspect segments" };
                                                    rsx! {
                                                        button {
                                                            r#type: "button",
                                                            class: "adm-wb-btn is-primary",
                                                            "data-testid": "wb-btn-inspect",
                                                            onclick: move |_| cb.call(tid_insp.clone()),
                                                            "{lbl}"
                                                        }
                                                    }
                                                }
                                            }
                                            if is_done {
                                                button {
                                                    r#type: "button",
                                                    class: "adm-wb-btn is-primary",
                                                    "data-testid": "wb-btn-open-file",
                                                    onclick: move |_| {
                                                        ipc_open.send(MessageBody::OpenTaskFile {
                                                            task_id: tid_open.clone(),
                                                        });
                                                    },
                                                    if zh_cn { "打开 / 分享" } else { "Open / Share" }
                                                }
                                            } else {
                                                button {
                                                    r#type: "button",
                                                    class: "adm-wb-btn",
                                                    "data-testid": "wb-btn-toggle-run",
                                                    onclick: move |_| {
                                                        let body = if is_active {
                                                            MessageBody::CancelTask { task_id: tid_toggle.clone() }
                                                        } else {
                                                            MessageBody::ResumeTask { task_id: tid_toggle.clone() }
                                                        };
                                                        ipc_toggle.send_and_refresh_tasks(body);
                                                    },
                                                    if is_active {
                                                        if zh_cn { "暂停" } else { "Pause" }
                                                    } else if zh_cn {
                                                        "继续"
                                                    } else {
                                                        "Resume"
                                                    }
                                                }
                                            }
                                            button {
                                                r#type: "button",
                                                class: "adm-wb-btn",
                                                "data-testid": "wb-btn-redownload",
                                                onclick: move |_| {
                                                    ipc_redl.send_and_refresh_tasks(
                                                        MessageBody::RedownloadTask {
                                                            task_id: tid_redl.clone(),
                                                        },
                                                    );
                                                },
                                                if zh_cn { "重置分段" } else { "Reset segments" }
                                            }
                                        }
                                    }

                                    ProbeCommandBar { task: task.clone() }
                                    SegmentStripPanel { task: task.clone(), zh_cn }
                                    TraceTerminalCard { task: task.clone() }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
