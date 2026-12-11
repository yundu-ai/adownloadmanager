use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::scheduler::files_tab::FilesTab;
use crate::components::scheduler::helpers::{quota_paused_tasks, tasks_in_queue_ordered};
use crate::components::scheduler::queue_list::QueueListPanel;
use crate::components::scheduler::quota_panel::QuotaPanel;
use crate::components::scheduler::schedule_tab::ScheduleTab;
use crate::i18n::tr;
use crate::icons::{IconCalendar, IconGauge, IconStack};
use crate::state::{ActiveView, DesktopState, SchedulerTab};

#[component]
pub fn SchedulerWorkbench(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let active_tab = snap.ui.scheduler_tab;
    let selected_queue = snap
        .ui
        .selected_scheduler_queue_id
        .as_deref()
        .and_then(|id| snap.queues.iter().find(|q| q.queue_id == id))
        .or_else(|| snap.queues.first())
        .cloned();
    let selected_queue_id = selected_queue
        .as_ref()
        .map(|q| q.queue_id.clone())
        .unwrap_or_default();
    let selected_files_count = if selected_queue_id.is_empty() {
        0
    } else {
        tasks_in_queue_ordered(&snap, &selected_queue_id).len()
    };
    let quota_paused_count = quota_paused_tasks(&snap).len();
    drop(snap);

    let s = tr(lang);
    let sc = s.scheduler;

    rsx! {
        section { class: "adm-sched-page", "data-testid": "view-scheduler",
            div { class: "adm-sched-header",
                div {
                    h2 { class: "adm-overview-title", "{s.views.scheduler_title}" }
                    p { class: "adm-overview-desc", "{s.views.scheduler_desc}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    "data-testid": "btn-scheduler-back",
                    onclick: move |_| state.write().ui.active_view = ActiveView::Tasks,
                    "{s.views.back_to_tasks}"
                }
            }

            div { class: "adm-sched-workbench",
                QueueListPanel {
                    state,
                    ipc: ipc.clone(),
                    selected_queue_id: selected_queue_id.clone(),
                }

                div { class: "adm-sched-detail",
                    div { class: "adm-sched-tabs", "data-testid": "scheduler-tabs",
                        button {
                            class: if active_tab == SchedulerTab::Schedule { "adm-sched-tab is-active" } else { "adm-sched-tab" },
                            "data-testid": "tab-scheduler-schedule",
                            onclick: move |_| state.write().ui.scheduler_tab = SchedulerTab::Schedule,
                            IconCalendar { size: 14 }
                            span { "{sc.tab_schedule}" }
                        }
                        button {
                            class: if active_tab == SchedulerTab::Files { "adm-sched-tab is-active" } else { "adm-sched-tab" },
                            "data-testid": "tab-scheduler-files",
                            onclick: move |_| state.write().ui.scheduler_tab = SchedulerTab::Files,
                            IconStack { size: 14 }
                            span { "{sc.tab_files}" }
                            span { class: "adm-nav-count num", "{selected_files_count}" }
                        }
                        button {
                            class: if active_tab == SchedulerTab::Quota { "adm-sched-tab is-active" } else { "adm-sched-tab" },
                            "data-testid": "tab-scheduler-quota",
                            onclick: move |_| state.write().ui.scheduler_tab = SchedulerTab::Quota,
                            IconGauge { size: 14 }
                            span { "{sc.tab_quota}" }
                            if quota_paused_count > 0 {
                                span { class: "adm-pill-warn num", "{quota_paused_count}" }
                            }
                        }
                    }

                    div { class: "adm-sched-tab-body",
                        match active_tab {
                            SchedulerTab::Schedule => {
                                if let Some(queue) = selected_queue.clone() {
                                    let qk = queue.queue_id.clone();
                                    rsx! {
                                        ScheduleTab {
                                            key: "sched-tab-{qk}",
                                            state,
                                            ipc: ipc.clone(),
                                            queue,
                                        }
                                    }
                                } else {
                                    rsx! {}
                                }
                            }
                            SchedulerTab::Files => {
                                if let Some(queue) = selected_queue {
                                    let qk = queue.queue_id.clone();
                                    rsx! {
                                        FilesTab {
                                            key: "files-tab-{qk}",
                                            state,
                                            ipc: ipc.clone(),
                                            queue,
                                        }
                                    }
                                } else {
                                    rsx! {}
                                }
                            }
                            SchedulerTab::Quota => rsx! {
                                QuotaPanel { state, ipc: ipc.clone() }
                            },
                        }
                    }
                }
            }
        }
    }
}
