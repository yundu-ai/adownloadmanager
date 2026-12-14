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
        "adm-sidebar is-collapsed"
    } else {
        "adm-sidebar"
    };

    let (conn_dot_cls, conn_label) = match &conn_status {
        ConnectionStatus::Connected => ("adm-conn-dot is-connected", s.common.connected),
        ConnectionStatus::Connecting => ("adm-conn-dot is-reconnecting", s.common.connecting),
        ConnectionStatus::Reconnecting => ("adm-conn-dot is-reconnecting", s.common.reconnecting),
        ConnectionStatus::Error(_) => ("adm-conn-dot is-error", s.common.disconnected),
    };

    let is_status_active = |target: SidebarFilter| {
        active_view == ActiveView::Tasks && filter == target
    };

    rsx! {
        aside {
            class: "{sidebar_class}",
            "data-testid": "sidebar",
            div { class: "adm-sidebar-scroll",
                // Status navigation section
                div { class: "adm-nav-section",
                    div { class: "adm-nav-heading", "{s.sidebar.section_status}" }
                    button {
                        class: if is_status_active(SidebarFilter::All) { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.filter_all}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::All;
                        },
                        span { class: "adm-nav-icon", IconInbox {} }
                        span { class: "adm-nav-label", "{s.sidebar.filter_all}" }
                        span { class: "adm-nav-count num", "{counts.all}" }
                    }
                    button {
                        class: if is_status_active(SidebarFilter::Active) { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.filter_active}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::Active;
                        },
                        span { class: "adm-nav-icon", IconArrowDown {} }
                        span { class: "adm-nav-label", "{s.sidebar.filter_active}" }
                        span { class: "adm-nav-count num", "{counts.active}" }
                    }
                    button {
                        class: if is_status_active(SidebarFilter::Queued) { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.filter_queued}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::Queued;
                        },
                        span { class: "adm-nav-icon", IconClock {} }
                        span { class: "adm-nav-label", "{s.sidebar.filter_queued}" }
                        span { class: "adm-nav-count num", "{counts.queued}" }
                    }
                    button {
                        class: if is_status_active(SidebarFilter::Completed) { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.filter_completed}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::Completed;
                        },
                        span { class: "adm-nav-icon", IconCheckCircle {} }
                        span { class: "adm-nav-label", "{s.sidebar.filter_completed}" }
                        span { class: "adm-nav-count num", "{counts.completed}" }
                    }
                    button {
                        class: if is_status_active(SidebarFilter::Paused) { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.filter_paused}",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Tasks;
                            st.filter = SidebarFilter::Paused;
                        },
                        span { class: "adm-nav-icon", IconPauseCircle {} }
                        span { class: "adm-nav-label", "{s.sidebar.filter_paused}" }
                        span { class: "adm-nav-count num", "{counts.paused}" }
                    }
                }

                // Dynamic Categories section
                if !categories.is_empty() {
                    div { class: "adm-nav-section",
                        div { class: "adm-nav-heading", "{s.sidebar.section_categories}" }
                        for cat in categories.iter() {
                            {
                                let cat_name = cat.name.clone();
                                let cat_count = counts.by_category.get(&cat.name).copied().unwrap_or(0);
                                let active = is_status_active(SidebarFilter::Category(cat.name.clone()));
                                rsx! {
                                    button {
                                        key: "cat-{cat.id}",
                                        class: if active { "adm-nav-item is-active" } else { "adm-nav-item" },
                                        title: "{cat_name}",
                                        onclick: move |_| {
                                            let mut st = state.write();
                                            st.ui.active_view = ActiveView::Tasks;
                                            st.filter = SidebarFilter::Category(cat_name.clone());
                                        },
                                        span { class: "adm-nav-icon", IconFolder {} }
                                        span { class: "adm-nav-label", "{cat.name}" }
                                        span { class: "adm-nav-count num", "{cat_count}" }
                                    }
                                }
                            }
                        }
                    }
                }

                // Queues section: Download Queue vs Sync Queue + scheduled clock + Start/Stop
                div { class: "adm-nav-section",
                    div { class: "adm-nav-heading", "{s.sidebar.section_queues}" }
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
                                "adm-queue-row is-drop-invalid"
                            } else if is_drop_hover {
                                "adm-queue-row is-drop-valid"
                            } else {
                                "adm-queue-row"
                            };
                            let kind_label = if is_sync {
                                s.sidebar.queue_sync_badge
                            } else {
                                s.sidebar.queue_download_badge
                            };
                            let kind_cls = if is_sync {
                                "adm-queue-kind is-sync"
                            } else {
                                "adm-queue-kind is-download"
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
                                        class: if active { "adm-nav-item is-active" } else { "adm-nav-item" },
                                        title: "{queue.name} ({kind_label})",
                                        onclick: move |_| {
                                            let mut st = state.write();
                                            st.ui.active_view = ActiveView::Tasks;
                                            st.filter = SidebarFilter::Queue(qid_filter.clone());
                                        },
                                        span { class: "adm-nav-icon",
                                            if is_sync {
                                                IconQueueSync {}
                                            } else {
                                                IconQueueDownload {}
                                            }
                                        }
                                        span { class: "adm-nav-label", "{queue.name}" }
                                        span { class: "adm-queue-meta",
                                            if is_scheduled {
                                                span {
                                                    class: "adm-queue-clock",
                                                    title: "{s.common.scheduled_tag}",
                                                    IconClock { size: 12 }
                                                }
                                            }
                                            span { class: "{kind_cls}", "{kind_label}" }
                                            span { class: "adm-nav-count num", "{q_count}" }
                                        }
                                    }
                                    button {
                                        class: if q_running { "adm-queue-toggle is-running" } else { "adm-queue-toggle" },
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

                // Workspace tools section: Scheduler & Site Grabber
                div { class: "adm-nav-section",
                    div { class: "adm-nav-heading", "{s.sidebar.section_tools}" }
                    button {
                        class: if active_view == ActiveView::Scheduler { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.nav_scheduler}",
                        onclick: move |_| {
                            state.write().ui.active_view = ActiveView::Scheduler;
                        },
                        span { class: "adm-nav-icon", IconCalendar {} }
                        span { class: "adm-nav-label", "{s.sidebar.nav_scheduler}" }
                    }
                    button {
                        class: if active_view == ActiveView::Grabber { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.nav_grabber}",
                        onclick: move |_| {
                            state.write().ui.active_view = ActiveView::Grabber;
                        },
                        span { class: "adm-nav-icon", IconGlobe {} }
                        span { class: "adm-nav-label", "{s.sidebar.nav_grabber}" }
                        if grabber_count > 0 {
                            span { class: "adm-nav-count num", "{grabber_count}" }
                        }
                    }
                    button {
                        class: if active_view == ActiveView::Publish { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.nav_publish}",
                        "data-testid": "nav-publish",
                        onclick: move |_| {
                            state.write().ui.active_view = ActiveView::Publish;
                        },
                        span { class: "adm-nav-icon", IconFilm {} }
                        span { class: "adm-nav-label", "{s.sidebar.nav_publish}" }
                        if publish_count > 0 {
                            span { class: "adm-nav-count num", "{publish_count}" }
                        }
                    }
                    button {
                        class: if active_view == ActiveView::Accounts { "adm-nav-item is-active" } else { "adm-nav-item" },
                        title: "{s.sidebar.nav_accounts}",
                        "data-testid": "nav-accounts",
                        onclick: move |_| {
                            state.write().ui.active_view = ActiveView::Accounts;
                        },
                        span { class: "adm-nav-icon", IconKey {} }
                        span { class: "adm-nav-label", "{s.sidebar.nav_accounts}" }
                        if account_count > 0 {
                            span { class: "adm-nav-count num", "{account_count}" }
                        }
                    }
                    button {
                        class: if active_view == ActiveView::Settings && active_settings_tab == SettingsTab::Plugins {
                            "adm-nav-item is-active"
                        } else {
                            "adm-nav-item"
                        },
                        title: "{s.settings.nav_plugins}",
                        "data-testid": "nav-plugins",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.active_view = ActiveView::Settings;
                            st.ui.active_settings_tab = SettingsTab::Plugins;
                            drop(st);
                            ipc_plugins.send(MessageBody::ListPlugins);
                        },
                        span { class: "adm-nav-icon", IconPuzzle {} }
                        span { class: "adm-nav-label", "{s.settings.nav_plugins}" }
                        if plugin_count > 0 {
                            span { class: "adm-nav-count num", "{plugin_count}" }
                        }
                    }
                }

                // Saved Grabber Projects section with crawling pulse, schedule clock & right-click menu
                GrabberNavSection { state, ipc: ipc.clone() }
            }

            // Bottom pinned Quota Mini-Gauge, Settings entry, and connection indicator
            div { class: "adm-sidebar-footer",
                QuotaMiniGauge { state, collapsed, lang }
                button {
                    class: if active_view == ActiveView::Settings && active_settings_tab != SettingsTab::Plugins {
                        "adm-nav-item is-active"
                    } else {
                        "adm-nav-item"
                    },
                    title: "{s.sidebar.nav_settings}",
                    onclick: move |_| {
                        let mut st = state.write();
                        if st.ui.active_view == ActiveView::Settings && st.ui.active_settings_tab == SettingsTab::Plugins {
                            st.ui.active_settings_tab = SettingsTab::General;
                        }
                        st.ui.active_view = ActiveView::Settings;
                    },
                    span { class: "adm-nav-icon", IconSliders {} }
                    span { class: "adm-nav-label", "{s.sidebar.nav_settings}" }
                }
                if !collapsed {
                    div { class: "adm-conn-bar",
                        span { class: "{conn_dot_cls}" }
                        span { "{conn_label}" }
                        if portable {
                            span { class: "adm-portable-tag", "{s.common.portable_badge}" }
                        }
                    }
                }
            }
        }
    }
}
