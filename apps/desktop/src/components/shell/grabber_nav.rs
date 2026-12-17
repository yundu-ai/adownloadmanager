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
    let collapsed = snap.ui.sidebar_collapsed;
    let lang = snap.ui.language;
    let active_view = snap.ui.active_view;
    let active_pid = snap.ui.grabber_project_id.clone();
    let projects = snap.grabber_projects.clone();
    drop(snap);

    let g = tr(lang).grabber;
    let nav_item_cls = |active: bool| -> &'static str {
        match (collapsed, active) {
            (true, true) => "flex items-center justify-center p-1.5 gap-2 w-full min-h-8 border-0 rounded-(--radius) bg-accent-soft text-primary font-semibold text-left transition-colors",
            (true, false) => "flex items-center justify-center p-1.5 gap-2 w-full min-h-8 border-0 rounded-(--radius) bg-transparent text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground text-left transition-colors",
            (false, true) => "flex items-center gap-2 w-full min-h-8 px-2 py-[5px] border-0 rounded-(--radius) bg-accent-soft text-primary font-semibold text-left transition-colors",
            (false, false) => "flex items-center gap-2 w-full min-h-8 px-2 py-[5px] border-0 rounded-(--radius) bg-transparent text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground text-left transition-colors",
        }
    };

    rsx! {
        div { class: "flex flex-col gap-0.5", "data-testid": "sidebar-grabber-projects",
            if !collapsed {
                div { class: "flex items-center justify-between pr-1",
                    div { class: "text-[11px] font-semibold tracking-[0.04em] uppercase text-muted-foreground px-2 pt-0.5 pb-1 truncate",
                        "{g.sidebar_section_projects}"
                    }
                    button {
                        r#type: "button",
                        class: "inline-flex items-center justify-center w-[22px] h-[22px] p-0 rounded-sm border border-border bg-card text-muted-foreground text-[12px] leading-none hover:bg-accent hover:text-foreground disabled:opacity-35 disabled:cursor-not-allowed transition-colors",
                        title: "{g.new_project_btn}",
                        "data-testid": "btn-sidebar-new-grabber",
                        onclick: move |_| state.write().open_grabber_new(),
                        IconPlus { size: 12 }
                    }
                }
            }

            if projects.is_empty() {
                button {
                    r#type: "button",
                    class: nav_item_cls(active_view == ActiveView::Grabber && active_pid.is_none()),
                    title: "{g.new_project_btn}",
                    onclick: move |_| state.write().open_grabber_new(),
                    span { class: "inline-flex items-center justify-center shrink-0 opacity-90", IconGlobe { size: 14 } }
                    if !collapsed {
                        span { class: "flex-1 min-w-0 truncate text-[12.5px]", "{g.sidebar_empty_projects}" }
                    }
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
                            "crawling" => "w-[7px] h-[7px] rounded-full shrink-0 bg-status-success animate-pulse",
                            "completed" => "w-[7px] h-[7px] rounded-full shrink-0 bg-primary",
                            "stopped" => "w-[7px] h-[7px] rounded-full shrink-0 bg-status-warning",
                            _ => "w-[7px] h-[7px] rounded-full shrink-0 bg-muted-foreground",
                        };
                        let count_cls = if is_selected {
                            "text-[11px] px-1.5 py-px rounded-full bg-primary/18 text-primary shrink-0 num"
                        } else {
                            "text-[11px] text-muted-foreground px-1.5 py-px rounded-full bg-muted shrink-0 num"
                        };

                        rsx! {
                            button {
                                key: "gproj-{pid}",
                                r#type: "button",
                                class: nav_item_cls(is_selected),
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
                                span { class: "inline-flex items-center justify-center shrink-0 opacity-90",
                                    span { class: "{dot_cls}" }
                                }
                                if !collapsed {
                                    span { class: "flex-1 min-w-0 truncate text-[12.5px]", "{label}" }
                                    span { class: "inline-flex items-center gap-1 shrink-0",
                                        if is_scheduled {
                                            span {
                                                class: "text-muted-foreground inline-flex",
                                                "data-testid": "sidebar-grabber-clock-{pid}",
                                                title: "{tr(lang).common.scheduled_tag}",
                                                IconClock { size: 12 }
                                            }
                                        }
                                        if res_count > 0 {
                                            span { class: "{count_cls}", "{res_count}" }
                                        }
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

    let menu_item_cls = "flex items-center gap-2 w-full px-[9px] py-1.5 border-0 rounded-sm bg-transparent text-popover-foreground text-[12.5px] text-left hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed transition-colors";

    rsx! {
        div {
            class: "fixed inset-0 z-60",
            onclick: move |_| menu_state.set(None),
            oncontextmenu: move |evt| {
                evt.prevent_default();
                menu_state.set(None);
            },
            div {
                class: "fixed z-61 min-w-[224px] p-[5px] rounded-lg border border-border bg-popover text-popover-foreground shadow-[0_14px_36px_oklch(0_0_0/20%)] flex flex-col gap-0.5",
                "data-testid": "grabber-context-menu",
                style: "left: {menu_x}px; top: {menu_y}px;",
                onclick: move |evt| evt.stop_propagation(),

                button {
                    r#type: "button",
                    class: menu_item_cls,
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
                    class: menu_item_cls,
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
                    class: menu_item_cls,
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

                div { class: "h-px my-1 mx-0.5 bg-border" }

                button {
                    r#type: "button",
                    class: "flex items-center gap-2 w-full px-[9px] py-1.5 border-0 rounded-sm bg-transparent text-status-danger text-[12.5px] text-left hover:bg-danger-soft disabled:opacity-45 disabled:cursor-not-allowed transition-colors",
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
