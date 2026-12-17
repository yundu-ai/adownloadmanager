use adm_ipc::{MessageBody, QueueType};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::scheduler::helpers::{
    evaluate_cross_queue_drop, format_rejected_drop_notice,
};
use crate::components::shell::grabber_nav::GrabberNavSection;
use crate::components::shell::quota_gauge::QuotaMiniGauge;
use crate::i18n::tr;
use crate::icons::{
    IconArrowDown, IconCalendar, IconCheckCircle, IconClock, IconFilm, IconFolder, IconGlobe,
    IconInbox, IconKey, IconPauseCircle, IconPlay, IconPuzzle, IconQueueDownload, IconQueueSync,
    IconSliders, IconStop,
};
use crate::state::{ActiveView, ConnectionStatus, DesktopState, SettingsTab, SidebarFilter};

#[component]
pub fn Sidebar(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let collapsed = snap.ui.sidebar_collapsed;
    let lang = snap.ui.language;
    let active_view = snap.ui.active_view;
    let active_settings_tab = snap.ui.active_settings_tab;
    let filter = snap.filter.clone();
    let counts = snap.sidebar_counts();
    let categories = snap.categories.clone();
    let queues = snap.queues.clone();
    let drag_ids_snap = snap.ui.dragging_task_ids.clone();
    let drag_over_qid = snap.ui.drag_over_queue_id.clone();
    let tasks_snap = snap.tasks.clone();
    let grabber_count = snap.grabber_projects.len();
    let publish_count = snap.creator.publish_tasks.len();
    let account_count = snap.creator.publish_accounts.len();
    let plugin_count = snap.plugins.plugins.len();
    let conn_status = snap.connection.status.clone();
    let portable = snap.connection.portable_mode;
    drop(snap);
    let ipc_plugins = ipc.clone();

    let s = tr(lang);
    let sidebar_class = if collapsed {
        "adm-sidebar is-collapsed w-[62px] shrink-0 flex flex-col bg-sidebar text-sidebar-foreground border-r border-sidebar-border transition-[width] duration-200 overflow-hidden"
    } else {
        "adm-sidebar w-[244px] max-[980px]:w-[204px] shrink-0 flex flex-col bg-sidebar text-sidebar-foreground border-r border-sidebar-border transition-[width] duration-200 overflow-hidden"
    };

    let (conn_dot_cls, conn_label) = match &conn_status {
        ConnectionStatus::Connected => ("w-[7px] h-[7px] rounded-full shrink-0 bg-status-success", s.common.connected),
        ConnectionStatus::Connecting => ("w-[7px] h-[7px] rounded-full shrink-0 bg-status-warning", s.common.connecting),
        ConnectionStatus::Reconnecting => ("w-[7px] h-[7px] rounded-full shrink-0 bg-status-warning", s.common.reconnecting),
        ConnectionStatus::Error(_) => ("w-[7px] h-[7px] rounded-full shrink-0 bg-status-danger", s.common.disconnected),
    };

    let is_status_active = |target: SidebarFilter| {
        active_view == ActiveView::Tasks && filter == target
    };
    let nav_item_cls = |active: bool| -> &'static str {
        match (collapsed, active) {
            (true, true) => "flex items-center justify-center p-1.5 gap-2 w-full min-h-8 border-0 rounded-(--radius) bg-accent-soft text-primary font-semibold text-left transition-colors",
            (true, false) => "flex items-center justify-center p-1.5 gap-2 w-full min-h-8 border-0 rounded-(--radius) bg-transparent text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground text-left transition-colors",
            (false, true) => "flex items-center gap-2 w-full min-h-8 px-2 py-[5px] border-0 rounded-(--radius) bg-accent-soft text-primary font-semibold text-left transition-colors",
            (false, false) => "flex items-center gap-2 w-full min-h-8 px-2 py-[5px] border-0 rounded-(--radius) bg-transparent text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground text-left transition-colors",
        }
    };
    let queue_item_cls = |active: bool| -> &'static str {
        match (collapsed, active) {
            (true, true) => "flex-1 min-w-0 flex items-center justify-center p-1.5 gap-2 min-h-8 border-0 rounded-(--radius) bg-accent-soft text-primary font-semibold text-left transition-colors",
            (true, false) => "flex-1 min-w-0 flex items-center justify-center p-1.5 gap-2 min-h-8 border-0 rounded-(--radius) bg-transparent text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground text-left transition-colors",
            (false, true) => "flex-1 min-w-0 flex items-center gap-2 min-h-8 px-2 py-[5px] border-0 rounded-(--radius) bg-accent-soft text-primary font-semibold text-left transition-colors",
            (false, false) => "flex-1 min-w-0 flex items-center gap-2 min-h-8 px-2 py-[5px] border-0 rounded-(--radius) bg-transparent text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground text-left transition-colors",
        }
    };
    let nav_count_cls = |active: bool| -> &'static str {
        if active {
            "text-[11px] px-1.5 py-px rounded-full bg-primary/18 text-primary shrink-0 num"
        } else {
            "text-[11px] text-muted-foreground px-1.5 py-px rounded-full bg-muted shrink-0 num"
        }
    };
    let heading_cls = "text-[11px] font-semibold tracking-[0.04em] uppercase text-muted-foreground px-2 pt-0.5 pb-1 truncate";
    let icon_cls = "inline-flex items-center justify-center shrink-0 opacity-90";
    let label_cls = "flex-1 min-w-0 truncate text-[12.5px]";

    rsx! {
        aside {
            class: "{sidebar_class}",
            "data-testid": "sidebar",
            div { class: "flex-1 min-h-0 overflow-y-auto overflow-x-hidden px-2 py-2.5 flex flex-col gap-3.5",
                // Status navigation section
                div { class: "flex flex-col gap-0.5",
                    if !collapsed {
                        div { class: heading_cls, "{s.sidebar.section_status}" }
                    }
                    button {
                        class: nav_item_cls(is_status_active(SidebarFilter::All)),
                        title: "{s.sidebar.filter_all}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::All;
                        },
                        span { class: icon_cls, IconInbox {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.filter_all}" }
                            span { class: nav_count_cls(is_status_active(SidebarFilter::All)), "{counts.all}" }
                        }
                    }
                    button {
                        class: nav_item_cls(is_status_active(SidebarFilter::Active)),
                        title: "{s.sidebar.filter_active}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::Active;
                        },
                        span { class: icon_cls, IconArrowDown {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.filter_active}" }
                            span { class: nav_count_cls(is_status_active(SidebarFilter::Active)), "{counts.active}" }
                        }
                    }
                    button {
                        class: nav_item_cls(is_status_active(SidebarFilter::Queued)),
                        title: "{s.sidebar.filter_queued}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::Queued;
                        },
                        span { class: icon_cls, IconClock {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.filter_queued}" }
                            span { class: nav_count_cls(is_status_active(SidebarFilter::Queued)), "{counts.queued}" }
                        }
                    }
                    button {
                        class: nav_item_cls(is_status_active(SidebarFilter::Completed)),
                        title: "{s.sidebar.filter_completed}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::Completed;
                        },
                        span { class: icon_cls, IconCheckCircle {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.filter_completed}" }
                            span { class: nav_count_cls(is_status_active(SidebarFilter::Completed)), "{counts.completed}" }
                        }
                    }
                    button {
                        class: nav_item_cls(is_status_active(SidebarFilter::Paused)),
                        title: "{s.sidebar.filter_paused}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::Paused;
                        },
                        span { class: icon_cls, IconPauseCircle {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.filter_paused}" }
                            span { class: nav_count_cls(is_status_active(SidebarFilter::Paused)), "{counts.paused}" }
                        }
                    }
                }

                // Dynamic Categories section
                if !categories.is_empty() {
                    div { class: "flex flex-col gap-0.5",
                        if !collapsed {
                            div { class: heading_cls, "{s.sidebar.section_categories}" }
                        }
                        for cat in categories.iter() {
                            {
                                let cat_name = cat.name.clone();
                                let cat_count = counts.by_category.get(&cat.name).copied().unwrap_or(0);
                                let active = is_status_active(SidebarFilter::Category(cat.name.clone()));
                                rsx! {
                                    button {
                                        key: "cat-{cat.id}",
                                        class: nav_item_cls(active),
                                        title: "{cat_name}",
                                        onclick: move |_| {
                                            let mut st = state.write();
                                            st.ui.active_view = ActiveView::Tasks;
                                            st.filter = SidebarFilter::Category(cat_name.clone());
                                        },
                                        span { class: icon_cls, IconFolder {} }
                                        if !collapsed {
                                            span { class: label_cls, "{cat.name}" }
                                            span { class: nav_count_cls(active), "{cat_count}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Queues section: Download Queue vs Sync Queue + scheduled clock + Start/Stop
                div { class: "flex flex-col gap-0.5",
                    if !collapsed {
                        div { class: heading_cls, "{s.sidebar.section_queues}" }
                    }
                    for queue in queues.iter() {
                        {
                            let qid_filter = queue.queue_id.clone();
                            let qid_toggle = queue.queue_id.clone();
                            let qid_over = queue.queue_id.clone();
                            let qid_leave = queue.queue_id.clone();
                            let queue_for_drop = queue.clone();
                            let q_running = queue.running;
                            let is_sync = queue.queue_type == QueueType::Sync;
                            let is_scheduled = queue.schedule.start_enabled
                                || queue.schedule.stop_enabled
                                || queue.schedule.start_on_startup;
                            let q_count = counts.by_queue.get(&queue.queue_id).copied().unwrap_or(0);
                            let active = is_status_active(SidebarFilter::Queue(queue.queue_id.clone()));
                            let is_drop_hover = drag_over_qid.as_deref() == Some(queue.queue_id.as_str())
                                && !drag_ids_snap.is_empty();
                            let drop_invalid = is_drop_hover
                                && !evaluate_cross_queue_drop(&tasks_snap, &drag_ids_snap, queue)
                                    .rejected_completed_names
                                    .is_empty();
                            let row_cls = if drop_invalid {
                                "adm-queue-row is-drop-invalid flex items-center gap-1 rounded-(--radius) bg-danger-soft outline-2 outline-status-danger -outline-offset-1"
                            } else if is_drop_hover {
                                "adm-queue-row is-drop-valid flex items-center gap-1 rounded-(--radius) bg-accent-soft outline-2 outline-primary -outline-offset-1"
                            } else {
                                "adm-queue-row flex items-center gap-1"
                            };
                            let kind_label = if is_sync {
                                s.sidebar.queue_sync_badge
                            } else {
                                s.sidebar.queue_download_badge
                            };
                            let kind_cls = if is_sync {
                                "text-[10px] px-[5px] py-px rounded-sm font-semibold bg-info-soft text-status-info"
                            } else {
                                "text-[10px] px-[5px] py-px rounded-sm font-semibold bg-accent-soft text-primary"
                            };
                            let toggle_cls = if q_running {
                                "w-[26px] h-[26px] shrink-0 inline-flex items-center justify-center rounded-sm border border-status-success/45 bg-card text-status-success hover:bg-accent transition-colors"
                            } else {
                                "w-[26px] h-[26px] shrink-0 inline-flex items-center justify-center rounded-sm border border-border bg-card text-muted-foreground hover:bg-accent hover:text-foreground transition-colors"
                            };
                            let toggle_title = if q_running {
                                s.sidebar.queue_stop
                            } else {
                                s.sidebar.queue_start
                            };
                            let ipc_btn = ipc.clone();
                            let ipc_drop = ipc.clone();

                            rsx! {
                                div {
                                    key: "queue-{queue.queue_id}",
                                    class: "{row_cls}",
                                    "data-testid": "sidebar-queue-{queue.queue_id}",
                                    "data-queue-type": if is_sync { "sync" } else { "download" },
                                    ondragover: move |evt| {
                                        if !state.read().ui.dragging_task_ids.is_empty() {
                                            evt.prevent_default();
                                            if state.read().ui.drag_over_queue_id.as_deref() != Some(qid_over.as_str()) {
                                                state.write().ui.drag_over_queue_id = Some(qid_over.clone());
                                            }
                                        }
                                    },
                                    ondragleave: move |_| {
                                        if state.read().ui.drag_over_queue_id.as_deref() == Some(qid_leave.as_str()) {
                                            state.write().ui.drag_over_queue_id = None;
                                        }
                                    },
                                    ondrop: move |evt| {
                                        evt.prevent_default();
                                        let (plan, drop_lang) = {
                                            let mut st = state.write();
                                            let dragged = std::mem::take(&mut st.ui.dragging_task_ids);
                                            st.ui.drag_over_queue_id = None;
                                            let plan = evaluate_cross_queue_drop(&st.tasks, &dragged, &queue_for_drop);
                                            (plan, st.ui.language)
                                        };
                                        if !plan.movable_ids.is_empty() {
                                            for tid in plan.movable_ids.iter() {
                                                ipc_drop.send(MessageBody::MoveTask {
                                                    task_id: tid.clone(),
                                                    category: None,
                                                    queue_id: Some(queue_for_drop.queue_id.clone()),
                                                });
                                            }
                                            ipc_drop.send(MessageBody::ListTasks);
                                        }
                                        if !plan.rejected_completed_names.is_empty() {
                                            state.write().ui.transient_notice = Some(
                                                format_rejected_drop_notice(&plan.rejected_completed_names, drop_lang),
                                            );
                                        } else if !plan.movable_ids.is_empty() {
                                            let sc = tr(drop_lang).scheduler;
                                            state.write().ui.transient_notice = Some(format!(
                                                "{}: {} ({})",
                                                sc.dnd_moved_notice_prefix,
                                                queue_for_drop.name,
                                                plan.movable_ids.len()
                                            ));
                                        }
                                    },
                                    button {
                                        class: queue_item_cls(active),
                                        title: "{queue.name} ({kind_label})",
                                        onclick: move |_| {
                                            let mut st = state.write();
                                            st.ui.active_view = ActiveView::Tasks;
                                            st.filter = SidebarFilter::Queue(qid_filter.clone());
                                        },
                                        span { class: icon_cls,
                                            if is_sync {
                                                IconQueueSync {}
                                            } else {
                                                IconQueueDownload {}
                                            }
                                        }
                                        if !collapsed {
                                            span { class: label_cls, "{queue.name}" }
                                            span { class: "inline-flex items-center gap-1 shrink-0",
                                                if is_scheduled {
                                                    span {
                                                        class: "text-muted-foreground inline-flex",
                                                        title: "{s.common.scheduled_tag}",
                                                        IconClock { size: 12 }
                                                    }
                                                }
                                                span { class: "{kind_cls}", "{kind_label}" }
                                                span { class: nav_count_cls(active), "{q_count}" }
                                            }
                                        }
                                    }
                                    if !collapsed {
                                        button {
                                            class: "{toggle_cls}",
                                            title: "{toggle_title}",
                                            onclick: move |_| {
                                                if q_running {
                                                    ipc_btn.send(MessageBody::StopQueue {
                                                        queue_id: qid_toggle.clone(),
                                                    });
                                                } else {
                                                    ipc_btn.send(MessageBody::StartQueue {
                                                        queue_id: qid_toggle.clone(),
                                                    });
                                                }
                                            },
                                            if q_running {
                                                IconStop { size: 11 }
                                            } else {
                                                IconPlay { size: 11 }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Workspace tools section: Scheduler & Site Grabber
                div { class: "flex flex-col gap-0.5",
                    if !collapsed {
                        div { class: heading_cls, "{s.sidebar.section_tools}" }
                    }
                    button {
                        class: nav_item_cls(active_view == ActiveView::Scheduler),
                        title: "{s.sidebar.nav_scheduler}",
                        onclick: move |_| {
                            state.write().ui.active_view = ActiveView::Scheduler;
                        },
                        span { class: icon_cls, IconCalendar {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.nav_scheduler}" }
                        }
                    }
                    button {
                        class: nav_item_cls(active_view == ActiveView::Grabber),
                        title: "{s.sidebar.nav_grabber}",
                        onclick: move |_| {
                            state.write().ui.active_view = ActiveView::Grabber;
                        },
                        span { class: icon_cls, IconGlobe {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.nav_grabber}" }
                            if grabber_count > 0 {
                                span { class: nav_count_cls(active_view == ActiveView::Grabber), "{grabber_count}" }
                            }
                        }
                    }
                    button {
                        class: nav_item_cls(active_view == ActiveView::Publish),
                        title: "{s.sidebar.nav_publish}",
                        "data-testid": "nav-publish",
                        onclick: move |_| {
                            state.write().ui.active_view = ActiveView::Publish;
                        },
                        span { class: icon_cls, IconFilm {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.nav_publish}" }
                            if publish_count > 0 {
                                span { class: nav_count_cls(active_view == ActiveView::Publish), "{publish_count}" }
                            }
                        }
                    }
                    button {
                        class: nav_item_cls(active_view == ActiveView::Accounts),
                        title: "{s.sidebar.nav_accounts}",
                        "data-testid": "nav-accounts",
                        onclick: move |_| {
                            state.write().ui.active_view = ActiveView::Accounts;
                        },
                        span { class: icon_cls, IconKey {} }
                        if !collapsed {
                            span { class: label_cls, "{s.sidebar.nav_accounts}" }
                            if account_count > 0 {
                                span { class: nav_count_cls(active_view == ActiveView::Accounts), "{account_count}" }
                            }
                        }
                    }
                    button {
                        class: nav_item_cls(active_view == ActiveView::Settings && active_settings_tab == SettingsTab::Plugins),
                        title: "{s.settings.nav_plugins}",
                        "data-testid": "nav-plugins",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Settings;
                            st.ui.active_settings_tab = SettingsTab::Plugins;
                            drop(st);
                            ipc_plugins.send(MessageBody::ListPlugins);
                        },
                        span { class: icon_cls, IconPuzzle {} }
                        if !collapsed {
                            span { class: label_cls, "{s.settings.nav_plugins}" }
                            if plugin_count > 0 {
                                span { class: nav_count_cls(active_view == ActiveView::Settings && active_settings_tab == SettingsTab::Plugins), "{plugin_count}" }
                            }
                        }
                    }
                }

                // Saved Grabber Projects section with crawling pulse, schedule clock & right-click menu
                GrabberNavSection { state, ipc: ipc.clone() }
            }

            // Bottom pinned Quota Mini-Gauge, Settings entry, and connection indicator
            div { class: "shrink-0 px-2 py-2.5 border-t border-sidebar-border flex flex-col gap-2",
                QuotaMiniGauge { state, collapsed, lang }
                button {
                    class: nav_item_cls(active_view == ActiveView::Settings && active_settings_tab != SettingsTab::Plugins),
                    title: "{s.sidebar.nav_settings}",
                    onclick: move |_| {
                        let mut st = state.write();
                        if st.ui.active_view == ActiveView::Settings && st.ui.active_settings_tab == SettingsTab::Plugins {
                            st.ui.active_settings_tab = SettingsTab::General;
                        }
                        st.ui.active_view = ActiveView::Settings;
                    },
                    span { class: icon_cls, IconSliders {} }
                    if !collapsed {
                        span { class: label_cls, "{s.sidebar.nav_settings}" }
                    }
                }
                if !collapsed {
                    div { class: "flex items-center gap-[7px] px-2 py-0.5 text-[11px] text-muted-foreground",
                        span { class: "{conn_dot_cls}" }
                        span { "{conn_label}" }
                        if portable {
                            span { class: "ml-auto text-[10px] font-semibold px-[5px] py-px rounded-sm bg-accent-soft text-primary", "{s.common.portable_badge}" }
                        }
                    }
                }
            }
        }
    }
}
