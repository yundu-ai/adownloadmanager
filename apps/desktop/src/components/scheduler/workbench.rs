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
        section { class: "flex-1 min-h-0 flex flex-col overflow-hidden px-[22px] pt-[18px] pb-4 gap-3.5", "data-testid": "view-scheduler",
            div { class: "shrink-0 flex items-start justify-between gap-4",
                div {
                    h2 { class: "m-0 mb-1 text-lg font-semibold", "{s.views.scheduler_title}" }
                    p { class: "m-0 text-[12.5px] text-muted-foreground", "{s.views.scheduler_desc}" }
                }
                button {
                    class: "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
                    "data-testid": "btn-scheduler-back",
                    onclick: move |_| state.write().ui.active_view = ActiveView::Tasks,
                    "{s.views.back_to_tasks}"
                }
            }

            div { class: "flex-1 min-h-0 grid grid-cols-[304px_minmax(0,1fr)] gap-3.5 overflow-hidden",
                QueueListPanel {
                    state,
                    ipc: ipc.clone(),
                    selected_queue_id: selected_queue_id.clone(),
                }

                div { class: "min-h-0 min-w-0 flex flex-col rounded-lg border border-border bg-card overflow-hidden",
                    div { class: "shrink-0 flex items-center gap-1 px-3 pt-2 bg-sidebar border-b border-border", "data-testid": "scheduler-tabs",
                        button {
                            class: if active_tab == SchedulerTab::Schedule {
                                "inline-flex items-center gap-1.5 h-[34px] px-3 border-0 border-b-2 border-primary rounded-t-(--radius) bg-card text-primary text-[12.5px] font-semibold transition-colors"
                            } else {
                                "inline-flex items-center gap-1.5 h-[34px] px-3 border-0 border-b-2 border-transparent rounded-t-(--radius) bg-transparent text-muted-foreground text-[12.5px] font-medium transition-colors hover:text-foreground hover:bg-accent"
                            },
                            "data-testid": "tab-scheduler-schedule",
                            onclick: move |_| state.write().ui.scheduler_tab = SchedulerTab::Schedule,
                            IconCalendar { size: 14 }
                            span { "{sc.tab_schedule}" }
                        }
                        button {
                            class: if active_tab == SchedulerTab::Files {
                                "inline-flex items-center gap-1.5 h-[34px] px-3 border-0 border-b-2 border-primary rounded-t-(--radius) bg-card text-primary text-[12.5px] font-semibold transition-colors"
                            } else {
                                "inline-flex items-center gap-1.5 h-[34px] px-3 border-0 border-b-2 border-transparent rounded-t-(--radius) bg-transparent text-muted-foreground text-[12.5px] font-medium transition-colors hover:text-foreground hover:bg-accent"
                            },
                            "data-testid": "tab-scheduler-files",
                            onclick: move |_| state.write().ui.scheduler_tab = SchedulerTab::Files,
                            IconStack { size: 14 }
                            span { "{sc.tab_files}" }
                            span { class: "text-[11px] text-muted-foreground px-1.5 py-0.5 rounded-full bg-muted shrink-0 num", "{selected_files_count}" }
                        }
                        button {
                            class: if active_tab == SchedulerTab::Quota {
                                "inline-flex items-center gap-1.5 h-[34px] px-3 border-0 border-b-2 border-primary rounded-t-(--radius) bg-card text-primary text-[12.5px] font-semibold transition-colors"
                            } else {
                                "inline-flex items-center gap-1.5 h-[34px] px-3 border-0 border-b-2 border-transparent rounded-t-(--radius) bg-transparent text-muted-foreground text-[12.5px] font-medium transition-colors hover:text-foreground hover:bg-accent"
                            },
                            "data-testid": "tab-scheduler-quota",
                            onclick: move |_| state.write().ui.scheduler_tab = SchedulerTab::Quota,
                            IconGauge { size: 14 }
                            span { "{sc.tab_quota}" }
                            if quota_paused_count > 0 {
                                span { class: "inline-flex items-center gap-1 min-h-[22px] px-[7px] py-0.5 rounded-full bg-warning-soft text-status-warning border border-status-warning/35 text-[11px] font-semibold whitespace-nowrap shrink-0 num", "{quota_paused_count}" }
                            }
                        }
                    }

                    div { class: "flex-1 min-h-0 overflow-y-auto p-4",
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
