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
use crate::i18n::tr;
use crate::icons::{IconAlertTriangle, IconCheckCircle, IconX};
use crate::state::{ActiveDialog, ActiveView, DesktopState};
use crate::updater::UpdateCheckStatus;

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
            div { class: "adm-update-banner", "data-testid": "update-available-banner",
                span { class: "adm-update-banner-msg",
                    IconCheckCircle { size: 14 }
                    span { "{s.settings.update_available_banner}: " }
                    strong { class: "num", "v{info.latest_version}" }
                }
                div { class: "adm-update-banner-actions",
                    button {
                        class: "adm-btn adm-btn-primary adm-btn-xs",
                        "data-testid": "btn-open-update-modal",
                        onclick: move |_| state.write().open_dialog(ActiveDialog::UpdateAvailable),
                        "{s.settings.btn_view_update}"
                    }
                    button {
                        class: "adm-mini-btn",
                        title: "{s.scheduler.dismiss_notice}",
                        "data-testid": "btn-dismiss-update-banner",
                        onclick: move |_| state.write().update_banner_dismissed = true,
                        IconX { size: 12 }
                    }
                }
            }
        }
        if let Some(notice) = transient_notice {
            div { class: "adm-notice-banner", "data-testid": "transient-notice-banner",
                span { class: "adm-notice-banner-msg",
                    IconAlertTriangle { size: 14 }
                    span { "{notice}" }
                }
                button {
                    class: "adm-mini-btn",
                    title: "{s.scheduler.dismiss_notice}",
                    "data-testid": "btn-dismiss-notice",
                    onclick: move |_| state.write().ui.transient_notice = None,
                    IconX { size: 12 }
                }
            }
        }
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
                    ActiveView::Scheduler => rsx! { SchedulerWorkbench { state, ipc: ipc.clone() } },
                    ActiveView::Grabber => rsx! { GrabberWorkbench { state, ipc: ipc.clone() } },
                    ActiveView::Publish => rsx! { PublishWorkbench { state, ipc: ipc.clone() } },
                    ActiveView::Accounts => rsx! { AccountsWorkbench { state, ipc: ipc.clone() } },
                    ActiveView::Settings => rsx! { SettingsCenter { state, ipc: ipc.clone() } },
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
