pub mod grabber_nav;
pub mod quota_gauge;
pub mod sidebar;
pub mod toolbar_customizer;
pub mod top_bar;

use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::grabber::GrabberWorkbench;
use crate::components::inspector::InspectorDrawer;
use crate::components::publish::{AccountsWorkbench, PublishWorkbench};
use crate::components::scheduler::SchedulerWorkbench;
use crate::components::settings::SettingsCenter;
use crate::components::shell::sidebar::Sidebar;
use crate::components::shell::top_bar::TopBar;
use crate::components::tasks::TaskTable;
use crate::format::format_speed;
use crate::i18n::{tr, Language};
use crate::icons::{IconAlertTriangle, IconCheckCircle, IconX};
use crate::prefs::{save_prefs, TaskViewMode};
use crate::state::{ActiveDialog, ActiveView, DesktopState};
use crate::updater::UpdateCheckStatus;

#[component]
pub fn ShellFrame(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let active_view = snap.ui.active_view;
    let task_view_mode = snap.ui.task_view_mode;
    let total_count = snap.tasks.len();
    let visible_tasks: Vec<_> = snap.visible_tasks().into_iter().cloned().collect();
    let visible_count = visible_tasks.len();
    let selected_count = snap.selected_ids.len();
    let active_task_id = snap
        .active_inspector_id
        .clone()
        .or_else(|| snap.selected_ids.first().cloned())
        .or_else(|| visible_tasks.first().map(|t| t.task_id.clone()));
    let search_query = snap.search_query.clone();
    let total_speed = snap.total_speed_bps();
    let total_conns = snap.total_active_connections();
    let ws_endpoint = if snap.connection.ws_url.is_empty() {
        format!("ws://127.0.0.1:{}", adm_ipc::DEFAULT_WS_PORT)
    } else {
        snap.connection.ws_url.clone()
    };
    let resolved_proxy = snap.resolved_proxy.clone();
    let transient_notice = snap.ui.transient_notice.clone();
    let available_update = if !snap.update_banner_dismissed {
        match &snap.update_status {
            UpdateCheckStatus::Available(info) => Some(info.clone()),
            _ => None,
        }
    } else {
        None
    };
    drop(snap);

    let s = tr(lang);

    rsx! {
        TopBar { state, ipc: ipc.clone() }
        if let Some(info) = available_update {
            div {
                class: "shrink-0 flex items-center justify-between gap-2.5 px-3.5 py-1.5 border-b border-primary/40 bg-accent-soft text-foreground text-[12px]",
                "data-testid": "update-available-banner",
                span { class: "inline-flex items-center gap-2",
                    IconCheckCircle { size: 14 }
                    span { "{s.settings.update_available_banner}: " }
                    strong { class: "num", "v{info.latest_version}" }
                }
                div { class: "inline-flex items-center gap-2",
                    button {
                        class: "inline-flex items-center justify-center gap-1 h-6 px-2 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[11.5px] font-semibold whitespace-nowrap hover:bg-primary/90 disabled:opacity-45 disabled:cursor-not-allowed transition-colors",
                        "data-testid": "btn-open-update-modal",
                        onclick: move |_| state.write().open_dialog(ActiveDialog::UpdateAvailable),
                        "{s.settings.btn_view_update}"
                    }
                    button {
                        class: "inline-flex items-center justify-center w-[22px] h-[22px] p-0 rounded-sm border border-border bg-card text-muted-foreground text-[12px] leading-none hover:bg-accent hover:text-foreground disabled:opacity-35 disabled:cursor-not-allowed transition-colors",
                        title: "{s.scheduler.dismiss_notice}",
                        "data-testid": "btn-dismiss-update-banner",
                        onclick: move |_| state.write().update_banner_dismissed = true,
                        IconX { size: 12 }
                    }
                }
            }
        }
        if let Some(notice) = transient_notice {
            div {
                class: "shrink-0 flex items-center justify-between gap-2.5 px-3.5 py-[7px] bg-warning-soft border-b border-status-warning/45 text-[12px]",
                "data-testid": "transient-notice-banner",
                span { class: "inline-flex items-center gap-[7px] min-w-0",
                    IconAlertTriangle { size: 14 }
                    span { "{notice}" }
                }
                button {
                    class: "inline-flex items-center justify-center w-[22px] h-[22px] p-0 rounded-sm border border-border bg-card text-muted-foreground text-[12px] leading-none hover:bg-accent hover:text-foreground disabled:opacity-35 disabled:cursor-not-allowed transition-colors",
                    title: "{s.scheduler.dismiss_notice}",
                    "data-testid": "btn-dismiss-notice",
                    onclick: move |_| state.write().ui.transient_notice = None,
                    IconX { size: 12 }
                }
            }
        }
        div { class: "flex flex-1 min-h-0 overflow-hidden",
            Sidebar { state, ipc: ipc.clone() }
            main { class: "flex-1 min-w-0 flex flex-col overflow-hidden bg-background", "data-testid": "main-pane",
                match active_view {
                    ActiveView::Tasks => match task_view_mode {
                        TaskViewMode::Workbench => {
                            let wb_ipc = ipc.to_transport();
                            rsx! {
                                div { class: "flex-1 min-h-0 flex overflow-hidden relative",
                                    adm_ui::WorkbenchPanel {
                                        app_label: "adm-desktop".to_string(),
                                        endpoint_label: ws_endpoint.clone(),
                                        tasks: visible_tasks.clone(),
                                        selected_id: active_task_id.clone(),
                                        search_query: search_query.clone(),
                                        total_speed_bps: total_speed,
                                        total_connections: total_conns,
                                        zh_cn: lang == Language::ZhCn,
                                        mobile_detail_open: false,
                                        show_chrome: true,
                                        show_table_switch: true,
                                        ipc: wb_ipc,
                                        on_select: move |tid: String| {
                                            state.write().select_single(&tid);
                                        },
                                        on_search: move |q: String| {
                                            state.write().search_query = q;
                                        },
                                        on_mobile_back: move |_| {},
                                        on_new_download: move |_| {
                                            state.write().open_dialog(ActiveDialog::AddDownload {
                                                initial_url: None,
                                            });
                                        },
                                        on_open_inspector: Some(EventHandler::new(move |tid: String| {
                                            state.write().select_single(&tid);
                                        })),
                                        on_switch_to_table: Some(EventHandler::new(move |_| {
                                            let prefs = {
                                                let mut st = state.write();
                                                st.ui.task_view_mode = TaskViewMode::Table;
                                                st.sync_prefs_from_ui()
                                            };
                                            save_prefs(&prefs);
                                        })),
                                    }
                                    InspectorDrawer { state, ipc: ipc.clone() }
                                }
                            }
                        }
                        TaskViewMode::Table => rsx! {
                            div { class: "flex-1 min-h-0 flex overflow-hidden relative",
                                TaskTable { state, ipc: ipc.clone() }
                                InspectorDrawer { state, ipc: ipc.clone() }
                            }
                        },
                    },
                    ActiveView::Scheduler => rsx! { SchedulerWorkbench { state, ipc: ipc.clone() } },
                    ActiveView::Grabber => rsx! { GrabberWorkbench { state, ipc: ipc.clone() } },
                    ActiveView::Publish => rsx! { PublishWorkbench { state, ipc: ipc.clone() } },
                    ActiveView::Accounts => rsx! { AccountsWorkbench { state, ipc: ipc.clone() } },
                    ActiveView::Settings => rsx! { SettingsCenter { state, ipc: ipc.clone() } },
                }
                footer { class: "h-7 shrink-0 px-3.5 border-t border-border bg-sidebar flex items-center justify-between text-[11.5px] text-muted-foreground",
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
