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

const WB_BTN: &str = "inline-flex items-center justify-center gap-[6px] h-[30px] px-[11px] rounded-md border border-terminal-border bg-card/70 text-terminal-foreground font-mono text-[12px] font-medium cursor-pointer transition-[background,border-color] duration-140 ease-out hover:bg-accent hover:border-[color-mix(in_oklch,var(--primary)_40%,var(--terminal-border))]";
const WB_BTN_PRIMARY: &str = "inline-flex items-center justify-center gap-[6px] h-[30px] px-[11px] rounded-md border border-transparent bg-primary text-primary-foreground font-mono text-[12px] font-semibold cursor-pointer transition-[background,border-color] duration-140 ease-out hover:bg-[color-mix(in_oklch,var(--primary)_88%,white)]";
const WB_MOBILE_BACK: &str = "hidden max-[960px]:group-data-[mobile-detail=true]:inline-flex items-center justify-center gap-[6px] mb-1 h-[30px] px-[11px] rounded-md border border-terminal-border bg-card/70 text-terminal-foreground font-mono text-[12px] font-medium cursor-pointer transition-[background,border-color] duration-140 ease-out hover:bg-accent hover:border-[color-mix(in_oklch,var(--primary)_40%,var(--terminal-border))]";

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

    let mobile_detail_attr = if mobile_detail_open { "true" } else { "false" };
    let filter_ph = if zh_cn { "筛选任务" } else { "Filter tasks" };

    rsx! {
        section {
            class: "group flex-1 min-h-0 flex flex-col bg-terminal text-terminal-foreground overflow-hidden",
            "data-testid": "adm-workbench-stage",
            "data-mobile-detail": "{mobile_detail_attr}",
            if show_chrome {
                div {
                    class: "shrink-0 flex flex-wrap items-center gap-[10px] px-[14px] py-[9px] border-b border-terminal-border bg-[color-mix(in_oklch,var(--card)_82%,var(--terminal))] text-[12px] text-terminal-muted",
                    "data-testid": "wb-chrome-bar",
                    span { class: "inline-flex gap-[6px] items-center", "aria-hidden": "true",
                        i { class: "block w-[9px] h-[9px] rounded-full bg-foreground/20" }
                        i { class: "block w-[9px] h-[9px] rounded-full bg-foreground/20" }
                        i { class: "block w-[9px] h-[9px] rounded-full bg-foreground/20" }
                    }
                    span { class: "font-mono text-[12px] text-terminal-muted truncate",
                        strong { class: "text-foreground font-semibold", "{app_label}" }
                        " · {endpoint_label}"
                    }
                    div { class: "ml-auto inline-flex items-center gap-[10px]",
                        span {
                            class: "inline-flex items-center gap-[7px] font-mono text-[12px] tabular-nums text-primary whitespace-nowrap",
                            "data-testid": "wb-telemetry-pill",
                            i {
                                class: "w-[6px] h-[6px] rounded-full bg-primary animate-[adm-wb-pulse_1.8s_ease-in-out_infinite] motion-reduce:animate-none in-data-[reduced-motion=true]:animate-none",
                                "aria-hidden": "true",
                            }
                            "{total_connections} conn · {format_speed(total_speed_bps)}"
                        }
                        label { class: "inline-flex items-center gap-[6px] h-[27px] px-[9px] rounded-md border border-border bg-background/68 font-mono text-[11.5px] max-[960px]:w-full",
                            input {
                                id: "adm-wb-filter-input",
                                class: "w-[118px] border-0 outline-none bg-transparent text-foreground font-mono text-[11.5px] placeholder:text-terminal-muted max-[960px]:flex-1 max-[960px]:w-auto",
                                r#type: "text",
                                placeholder: "{filter_ph}",
                                value: "{search_query}",
                                oninput: move |evt| on_search.call(evt.value()),
                            }
                            kbd { class: "inline-flex items-center justify-center min-w-[17px] h-[17px] px-1 rounded-[4px] border border-border text-terminal-muted text-[10px] leading-none", "/" }
                        }
                        if show_table_switch {
                            if let Some(ref switch_cb) = on_switch_to_table {
                                {
                                    let cb = *switch_cb;
                                    let lbl = if zh_cn { "表格视图" } else { "Table view" };
                                    rsx! {
                                        button {
                                            r#type: "button",
                                            class: "{WB_BTN}",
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
                div {
                    class: "flex-1 flex flex-col items-center justify-center gap-[10px] p-8 text-center text-terminal-muted",
                    "data-testid": "wb-empty-state",
                    h3 { class: "m-0 text-[15px] font-semibold text-foreground",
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
                        class: "{WB_BTN_PRIMARY}",
                        "data-testid": "wb-btn-empty-new",
                        onclick: move |_| on_new_download.call(()),
                        if zh_cn { "+ 新建下载" } else { "+ New download" }
                    }
                }
            } else {
                div { class: "flex-1 min-h-0 flex overflow-hidden max-[960px]:flex-col",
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
                                div {
                                    class: "flex-1 min-w-0 min-h-0 overflow-y-auto p-[clamp(14px,1.5vw,24px)] flex flex-col gap-4 max-[960px]:group-data-[mobile-detail=false]:hidden",
                                    "data-testid": "wb-inspector-pane",
                                    button {
                                        r#type: "button",
                                        class: "{WB_MOBILE_BACK}",
                                        "data-testid": "wb-mobile-back",
                                        onclick: move |_| on_mobile_back.call(()),
                                        if zh_cn { "← 返回队列" } else { "← Queue" }
                                    }

                                    div { class: "flex flex-wrap items-start justify-between gap-3",
                                        div { class: "min-w-0 flex-1 flex flex-col gap-1",
                                            div {
                                                class: "text-[16px] font-[650] tracking-[-0.015em] text-foreground truncate",
                                                title: "{task.filename}",
                                                "{task.filename}"
                                            }
                                            div { class: "font-mono text-[12px] text-terminal-muted tabular-nums",
                                                "{size_str} · {proto} · {status_lbl}"
                                            }
                                        }
                                        div { class: "inline-flex flex-wrap items-center gap-2",
                                            if let Some(ref open_insp) = on_open_inspector {
                                                {
                                                    let cb = *open_insp;
                                                    let lbl = if zh_cn { "检查详情" } else { "Inspect segments" };
                                                    rsx! {
                                                        button {
                                                            r#type: "button",
                                                            class: "{WB_BTN_PRIMARY}",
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
                                                    class: "{WB_BTN_PRIMARY}",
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
                                                    class: "{WB_BTN}",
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
                                                class: "{WB_BTN}",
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
