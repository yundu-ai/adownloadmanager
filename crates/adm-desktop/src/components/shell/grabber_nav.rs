use adm_ipc::{GrabberProjectStatusDto, MessageBody};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::grabber::helpers::has_active_schedule;
use crate::i18n::tr;
use crate::icons::{IconCalendar, IconClock, IconEdit, IconGlobe, IconPlay, IconPlus, IconStop, IconTrash};
use crate::state::{ActiveView, DesktopState, GrabberMode};

#[derive(Debug, Clone, PartialEq)]
pub struct GrabberMenuState {
    pub project_id: String,
    pub x: f32,
    pub y: f32,
}

#[component]
pub fn GrabberNavSection(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let mut menu_state = use_signal(|| Option::<GrabberMenuState>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let active_view = snap.ui.active_view;
    let active_pid = snap.ui.grabber_project_id.clone();
    let projects = snap.grabber_projects.clone();
    drop(snap);

    let g = tr(lang).grabber;

    rsx! {
        div { class: "adm-nav-section", "data-testid": "sidebar-grabber-projects",
            div { class: "adm-grab-nav-head",
                div { class: "adm-nav-heading", "{g.sidebar_section_projects}" }
                button {
                    r#type: "button",
                    class: "adm-mini-btn",
                    title: "{g.new_project_btn}",
                    "data-testid": "btn-sidebar-new-grabber",
                    onclick: move |_| state.write().open_grabber_new(),
                    IconPlus { size: 12 }
                }
            }

            if projects.is_empty() {
                button {
                    r#type: "button",
                    class: if active_view == ActiveView::Grabber && active_pid.is_none() {
                        "adm-nav-item is-active"
                    } else {
                        "adm-nav-item"
                    },
                    title: "{g.new_project_btn}",
                    onclick: move |_| state.write().open_grabber_new(),
                    span { class: "adm-nav-icon", IconGlobe { size: 14 } }
                    span { class: "adm-nav-label", "{g.sidebar_empty_projects}" }
                }
            } else {
                for project in projects.iter() {
                    {
                        let pid = project.config.project_id.clone();
                        let pid_click = pid.clone();
                        let pid_ctx = pid.clone();
                        let is_crawling = project.state == "crawling";
                        let is_scheduled = has_active_schedule(&project.config.schedule);
                        let has_results = is_crawling || !project.resources.is_empty();
                        let is_selected = active_view == ActiveView::Grabber
                            && active_pid.as_deref() == Some(pid.as_str());
                        let label = if project.config.name.trim().is_empty() {
                            project.config.start_url.clone()
                        } else {
                            project.config.name.clone()
                        };
                        let res_count = project.resources.len();
                        let dot_cls = match project.state.as_str() {
                            "crawling" => "adm-crawl-dot is-crawling",
                            "completed" => "adm-crawl-dot is-completed",
                            "stopped" => "adm-crawl-dot is-stopped",
                            _ => "adm-crawl-dot",
                        };

                        rsx! {
                            button {
                                key: "gproj-{pid}",
                                r#type: "button",
                                class: if is_selected { "adm-nav-item is-active" } else { "adm-nav-item" },
                                title: "{label}",
                                "data-testid": "sidebar-grabber-{pid}",
                                "data-grabber-state": "{project.state}",
                                onclick: move |_| {
                                    let mode = if has_results {
                                        GrabberMode::Results
                                    } else {
                                        GrabberMode::Wizard
                                    };
                                    state.write().open_grabber_project(pid_click.clone(), mode, 1);
                                },
                                oncontextmenu: move |evt| {
                                    evt.prevent_default();
                                    let coords = evt.client_coordinates();
                                    menu_state.set(Some(GrabberMenuState {
                                        project_id: pid_ctx.clone(),
                                        x: coords.x as f32,
                                        y: coords.y as f32,
                                    }));
                                },
                                span { class: "adm-nav-icon",
                                    span { class: "{dot_cls}" }
                                }
                                span { class: "adm-nav-label", "{label}" }
                                span { class: "adm-queue-meta",
                                    if is_scheduled {
                                        span {
                                            class: "adm-queue-clock",
                                            "data-testid": "sidebar-grabber-clock-{pid}",
                                            title: "{tr(lang).common.scheduled_tag}",
                                            IconClock { size: 12 }
                                        }
                                    }
                                    if res_count > 0 {
                                        span { class: "adm-nav-count num", "{res_count}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        GrabberProjectContextMenu { state, ipc, menu_state }
    }
}

#[component]
pub fn GrabberProjectContextMenu(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    mut menu_state: Signal<Option<GrabberMenuState>>,
) -> Element {
    let Some(ctx) = menu_state.read().clone() else {
        return rsx! {};
    };

    let snap = state.read();
    let lang = snap.ui.language;
    let Some(project): Option<GrabberProjectStatusDto> = snap
        .grabber_projects
        .iter()
        .find(|p| p.config.project_id == ctx.project_id)
        .cloned()
    else {
        return rsx! {};
    };
    drop(snap);

    let g = tr(lang).grabber;
    let is_crawling = project.state == "crawling";
    let pid_run = project.config.project_id.clone();
    let pid_edit = project.config.project_id.clone();
    let pid_sched = project.config.project_id.clone();
    let pid_del = project.config.project_id.clone();
    let ipc_run = ipc.clone();
    let ipc_del = ipc.clone();
    let menu_x = ctx.x.max(8.0);
    let menu_y = ctx.y.max(8.0);

    rsx! {
        div {
            class: "adm-menu-backdrop",
            onclick: move |_| menu_state.set(None),
            oncontextmenu: move |evt| {
                evt.prevent_default();
                menu_state.set(None);
            },
            div {
                class: "adm-context-menu",
                "data-testid": "grabber-context-menu",
                style: "left: {menu_x}px; top: {menu_y}px;",
                onclick: move |evt| evt.stop_propagation(),

                button {
                    r#type: "button",
                    class: "adm-menu-item",
                    "data-testid": "grabber-ctx-run-toggle",
                    onclick: move |_| {
                        if is_crawling {
                            ipc_run.send(MessageBody::StopGrabberProject {
                                project_id: pid_run.clone(),
                            });
                        } else {
                            ipc_run.send(MessageBody::StartGrabberProject {
                                project_id: pid_run.clone(),
                            });
                            state
                                .write()
                                .open_grabber_project(pid_run.clone(), GrabberMode::Results, 1);
                        }
                        menu_state.set(None);
                    },
                    if is_crawling {
                        IconStop { size: 13 }
                        span { "{g.ctx_stop_crawl}" }
                    } else {
                        IconPlay { size: 13 }
                        span { "{g.ctx_start_crawl}" }
                    }
                }

                button {
                    r#type: "button",
                    class: "adm-menu-item",
                    "data-testid": "grabber-ctx-edit",
                    onclick: move |_| {
                        state
                            .write()
                            .open_grabber_project(pid_edit.clone(), GrabberMode::Wizard, 1);
                        menu_state.set(None);
                    },
                    IconEdit { size: 13 }
                    span { "{g.ctx_edit_wizard}" }
                }

                button {
                    r#type: "button",
                    class: "adm-menu-item",
                    "data-testid": "grabber-ctx-schedule",
                    onclick: move |_| {
                        state
                            .write()
                            .open_grabber_project(pid_sched.clone(), GrabberMode::Wizard, 4);
                        menu_state.set(None);
                    },
                    IconCalendar { size: 13 }
                    span { "{g.ctx_schedule_step4}" }
                }

                div { class: "adm-menu-sep" }

                button {
                    r#type: "button",
                    class: "adm-menu-item is-danger",
                    "data-testid": "grabber-ctx-delete",
                    onclick: move |_| {
                        ipc_del.send(MessageBody::DeleteGrabberProject {
                            project_id: pid_del.clone(),
                        });
                        menu_state.set(None);
                    },
                    IconTrash { size: 13 }
                    span { "{g.ctx_delete_project}" }
                }
            }
        }
    }
}
