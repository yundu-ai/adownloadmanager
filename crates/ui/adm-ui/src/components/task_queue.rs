//! Left compact TASK / RATE queue column aligned with the official ADM Workbench UI.

use adm_ipc::TaskStatusDto;
use dioxus::prelude::*;

use crate::format::{
    derive_protocol_summary, derive_rate_badge, derive_task_badge, display_host, is_done_status,
};

#[component]
pub fn TaskQueueColumn(
    tasks: Vec<TaskStatusDto>,
    selected_id: Option<String>,
    zh_cn: bool,
    on_select: EventHandler<String>,
) -> Element {
    let col_task = if zh_cn { "任务" } else { "TASK" };
    let col_rate = if zh_cn { "速率" } else { "RATE" };

    rsx! {
        div {
            class: "w-[clamp(270px,31%,360px)] shrink-0 flex flex-col border-r border-terminal-border bg-terminal min-h-0 max-[960px]:w-full max-[960px]:border-r-0 max-[960px]:flex-1 max-[960px]:group-data-[mobile-detail=true]:hidden",
            "data-testid": "wb-queue-column",
            div {
                class: "shrink-0 flex items-center justify-between px-[14px] py-2 border-b border-terminal-border font-mono text-[11px] tracking-[0.04em] uppercase text-terminal-muted",
                span { "{col_task}" }
                span { "{col_rate}" }
            }
            ul { class: "flex-1 min-h-0 overflow-y-auto list-none m-0 p-2 flex flex-col gap-[2px]",
                for task in tasks.into_iter() {
                    {
                        let tid = task.task_id.clone();
                        let is_active = selected_id.as_deref() == Some(tid.as_str());
                        let is_tail = is_done_status(&task.status);
                        let (tag, tone) = derive_task_badge(&task);
                        let host = display_host(&task.url);
                        let proto = derive_protocol_summary(&task);
                        let (rate_txt, rate_muted) = derive_rate_badge(&task, zh_cn);

                        let state_cls = if is_active {
                            "bg-primary/13 border-primary/36 opacity-100"
                        } else if is_tail {
                            "border-transparent bg-transparent hover:bg-foreground/5 opacity-[0.62] hover:opacity-100"
                        } else {
                            "border-transparent bg-transparent hover:bg-foreground/5"
                        };
                        let btn_cls = format!(
                            "w-full flex items-center gap-[11px] px-[10px] py-[9px] rounded-lg border text-left text-foreground transition-[background,border-color,transform] duration-140 ease-out active:scale-[0.99] cursor-pointer {state_cls}"
                        );
                        let tone_cls = match tone {
                            1 => "bg-primary/18 text-primary",
                            2 => "bg-status-ok/18 text-status-ok",
                            3 => "bg-status-warn/18 text-status-warn",
                            4 => "bg-secondary text-secondary-foreground",
                            _ => "bg-muted text-muted-foreground",
                        };
                        let tag_cls = format!(
                            "w-8 h-8 shrink-0 rounded-md inline-flex items-center justify-center font-mono text-[11px] font-semibold {tone_cls}"
                        );
                        let rate_cls = if rate_muted {
                            "shrink-0 font-mono text-[12px] tabular-nums text-terminal-muted"
                        } else {
                            "shrink-0 font-mono text-[12px] tabular-nums text-primary"
                        };

                        rsx! {
                            li { key: "{tid}",
                                button {
                                    r#type: "button",
                                    class: "{btn_cls}",
                                    "data-testid": "wb-task-item-{tid}",
                                    onclick: move |_| on_select.call(tid.clone()),
                                    span { class: "{tag_cls}", "aria-hidden": "true", "{tag}" }
                                    span { class: "flex-1 min-w-0 flex flex-col gap-[2px]",
                                        span {
                                            class: "text-[12.5px] font-[550] text-foreground truncate",
                                            title: "{task.filename}",
                                            "{task.filename}"
                                        }
                                        span { class: "font-mono text-[11px] text-terminal-muted truncate", "{host} · {proto}" }
                                    }
                                    span { class: "{rate_cls}", "{rate_txt}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
