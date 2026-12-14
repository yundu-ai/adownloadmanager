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
        div { class: "adm-wb-queue", "data-testid": "wb-queue-column",
            div { class: "adm-wb-queue-head",
                span { "{col_task}" }
                span { "{col_rate}" }
            }
            ul { class: "adm-wb-queue-list",
                for task in tasks.into_iter() {
                    {
                        let tid = task.task_id.clone();
                        let is_active = selected_id.as_deref() == Some(tid.as_str());
                        let is_tail = is_done_status(&task.status);
                        let (tag, tone) = derive_task_badge(&task);
                        let host = display_host(&task.url);
                        let proto = derive_protocol_summary(&task);
                        let (rate_txt, rate_muted) = derive_rate_badge(&task, zh_cn);

                        let mut btn_cls = String::from("adm-wb-task-btn");
                        if is_active {
                            btn_cls.push_str(" is-active");
                        }
                        if is_tail {
                            btn_cls.push_str(" is-tail");
                        }
                        let tag_cls = format!("adm-wb-tag tone-{tone}");
                        let rate_cls = if rate_muted {
                            "adm-wb-task-rate is-muted"
                        } else {
                            "adm-wb-task-rate"
                        };

                        rsx! {
                            li { key: "{tid}",
                                button {
                                    r#type: "button",
                                    class: "{btn_cls}",
                                    "data-testid": "wb-task-item-{tid}",
                                    onclick: move |_| on_select.call(tid.clone()),
                                    span { class: "{tag_cls}", "aria-hidden": "true", "{tag}" }
                                    span { class: "adm-wb-task-meta",
                                        span { class: "adm-wb-task-name", title: "{task.filename}", "{task.filename}" }
                                        span { class: "adm-wb-task-sub", "{host} · {proto}" }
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
