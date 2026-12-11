pub mod quota_gauge;
pub mod sidebar;
pub mod toolbar_customizer;
pub mod top_bar;

use adm_ipc::{MessageBody, QueueType};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::inspector::InspectorDrawer;
use crate::components::shell::sidebar::Sidebar;
use crate::components::shell::top_bar::TopBar;
use crate::components::tasks::TaskTable;
use crate::format::{format_bytes, format_speed};
use crate::i18n::tr;
use crate::prefs::{save_prefs, DensityMode, VisualPreset};
use crate::state::{ActiveView, DesktopState};

#[component]
pub fn ShellFrame(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let active_view = snap.ui.active_view;
    let total_count = snap.tasks.len();
    let visible_count = snap.visible_tasks().len();
    let selected_count = snap.selected_ids.len();
    let total_speed = snap.total_speed_bps();
    let resolved_proxy = snap.resolved_proxy.clone();
    drop(snap);

    let s = tr(lang);

    rsx! {
        TopBar { state, ipc: ipc.clone() }
        div { class: "adm-workspace",
            Sidebar { state, ipc: ipc.clone() }
            main { class: "adm-main", "data-testid": "main-pane",
                match active_view {
                    ActiveView::Tasks => rsx! {
                        div { class: "adm-tasks-stage",
                            TaskTable { state, ipc: ipc.clone() }
                            InspectorDrawer { state, ipc: ipc.clone() }
                        }
                    },
                    ActiveView::Scheduler => rsx! { SchedulerOverview { state, ipc: ipc.clone() } },
                    ActiveView::Grabber => rsx! { GrabberOverview { state } },
                    ActiveView::Settings => rsx! { SettingsOverview { state } },
                }
                footer { class: "adm-footer-strip",
                    span { class: "num",
                        "{visible_count} / {total_count} {s.common.tasks_unit}"
                        if selected_count > 0 {
                            " · {s.table.selected_prefix} {selected_count}"
                        }
                    }
                    span { class: "num",
                        if !resolved_proxy.is_empty() {
                            "{s.views.proxy_info_label}: {resolved_proxy} · "
                        }
                        "{format_speed(total_speed)}"
                    }
                }
            }
        }
    }
}

#[component]
fn SchedulerOverview(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let queues = snap.queues.clone();
    let quota = snap.quota.clone();
    drop(snap);
    let s = tr(lang);

    rsx! {
        section { class: "adm-overview", "data-testid": "view-scheduler",
            div { class: "adm-overview-header",
                div {
                    h2 { class: "adm-overview-title", "{s.views.scheduler_title}" }
                    p { class: "adm-overview-desc", "{s.views.scheduler_desc}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    onclick: move |_| state.write().ui.active_view = ActiveView::Tasks,
                    "{s.views.back_to_tasks}"
                }
            }
            div { class: "adm-card-grid",
                for q in queues.into_iter() {
                    {
                        let qid = q.queue_id.clone();
                        let running = q.running;
                        let is_sync = q.queue_type == QueueType::Sync;
                        let kind = if is_sync {
                            s.sidebar.queue_sync_badge
                        } else {
                            s.sidebar.queue_download_badge
                        };
                        let ipc_btn = ipc.clone();
                        rsx! {
                            div { key: "sched-q-{qid}", class: "adm-card",
                                div { class: "adm-card-title",
                                    span { "{q.name}" }
                                    span { class: if is_sync { "adm-queue-kind is-sync" } else { "adm-queue-kind is-download" }, "{kind}" }
                                }
                                div { class: "num", "max_concurrent: {q.max_concurrent}" }
                                button {
                                    class: "adm-btn adm-btn-subtle",
                                    onclick: move |_| {
                                        if running {
                                            ipc_btn.send(MessageBody::StopQueue { queue_id: qid.clone() });
                                        } else {
                                            ipc_btn.send(MessageBody::StartQueue { queue_id: qid.clone() });
                                        }
                                    },
                                    if running { "{s.sidebar.queue_stop}" } else { "{s.sidebar.queue_start}" }
                                }
                            }
                        }
                    }
                }
                if let Some(q) = quota {
                    div { class: "adm-card",
                        div { class: "adm-card-title", span { "{s.sidebar.quota_title}" } }
                        div { class: "num",
                            if q.enabled {
                                "{format_bytes(q.used_bytes)} / {format_bytes(q.limit_bytes)}"
                            } else {
                                "{s.sidebar.quota_disabled}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn GrabberOverview(mut state: Signal<DesktopState>) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let projects_count = snap.grabber_projects.len();
    let templates_count = snap.grabber_templates.len();
    drop(snap);
    let s = tr(lang);

    rsx! {
        section { class: "adm-overview", "data-testid": "view-grabber",
            div { class: "adm-overview-header",
                div {
                    h2 { class: "adm-overview-title", "{s.views.grabber_title}" }
                    p { class: "adm-overview-desc", "{s.views.grabber_desc}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    onclick: move |_| state.write().ui.active_view = ActiveView::Tasks,
                    "{s.views.back_to_tasks}"
                }
            }
            div { class: "adm-card-grid",
                div { class: "adm-card",
                    div { class: "adm-card-title", span { "{s.views.projects_count_label}" } }
                    div { class: "num", "{projects_count}" }
                }
                div { class: "adm-card",
                    div { class: "adm-card-title", span { "{s.views.templates_count_label}" } }
                    div { class: "num", "{templates_count}" }
                }
            }
        }
    }
}

#[component]
fn SettingsOverview(mut state: Signal<DesktopState>) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let preset = snap.ui.preset;
    let density = snap.ui.density;
    let reduced_motion = snap.ui.reduced_motion;
    let daemon_ver = snap.connection.daemon_version.clone();
    let download_dir = snap.settings.download_dir.clone();
    drop(snap);
    let s = tr(lang);

    rsx! {
        section { class: "adm-overview", "data-testid": "view-settings",
            div { class: "adm-overview-header",
                div {
                    h2 { class: "adm-overview-title", "{s.views.settings_title}" }
                    p { class: "adm-overview-desc", "{s.views.settings_desc}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    onclick: move |_| state.write().ui.active_view = ActiveView::Tasks,
                    "{s.views.back_to_tasks}"
                }
            }
            div { class: "adm-card-grid",
                div { class: "adm-card",
                    div { class: "adm-card-title", span { "{s.views.preset_label}" } }
                    div { class: "adm-chip-group",
                        for (mode, label) in [
                            (VisualPreset::Modern, s.views.preset_modern),
                            (VisualPreset::Classic, s.views.preset_classic),
                            (VisualPreset::HighContrast, s.views.preset_high_contrast),
                        ] {
                            button {
                                class: if preset == mode { "adm-chip is-active" } else { "adm-chip" },
                                onclick: move |_| {
                                    let prefs = {
                                        let mut st = state.write();
                                        st.ui.preset = mode;
                                        st.sync_prefs_from_ui()
                                    };
                                    save_prefs(&prefs);
                                },
                                "{label}"
                            }
                        }
                    }
                }
                div { class: "adm-card",
                    div { class: "adm-card-title", span { "{s.views.density_label}" } }
                    div { class: "adm-chip-group",
                        for (mode, label) in [
                            (DensityMode::Compact, s.views.density_compact),
                            (DensityMode::Comfortable, s.views.density_comfortable),
                            (DensityMode::Spacious, s.views.density_spacious),
                        ] {
                            button {
                                class: if density == mode { "adm-chip is-active" } else { "adm-chip" },
                                onclick: move |_| {
                                    let prefs = {
                                        let mut st = state.write();
                                        st.ui.density = mode;
                                        st.sync_prefs_from_ui()
                                    };
                                    save_prefs(&prefs);
                                },
                                "{label}"
                            }
                        }
                    }
                    button {
                        class: if reduced_motion { "adm-chip is-active" } else { "adm-chip" },
                        onclick: move |_| {
                            let prefs = {
                                let mut st = state.write();
                                st.ui.reduced_motion = !st.ui.reduced_motion;
                                st.sync_prefs_from_ui()
                            };
                            save_prefs(&prefs);
                        },
                        "{s.views.reduced_motion_label}"
                    }
                }
                div { class: "adm-card",
                    div { class: "adm-card-title", span { "{s.views.daemon_info_label}" } }
                    div { class: "num",
                        if daemon_ver.is_empty() { "adm-daemon" } else { "v{daemon_ver}" }
                    }
                    div { class: "adm-overview-desc", "{s.views.download_dir_label}: {download_dir}" }
                }
            }
        }
    }
}
