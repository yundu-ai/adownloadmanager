use adm_ipc::GrabberProjectConfigDto;
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::grabber::results::GrabberResults;
use crate::components::grabber::wizard::GrabberWizard;
use crate::i18n::tr;
use crate::icons::IconPlus;
use crate::state::{ActiveView, DesktopState, GrabberMode};

#[component]
pub fn GrabberWorkbench(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let mode = snap.ui.grabber_mode;
    let selected_id = snap.ui.grabber_project_id.clone();
    let selected_project = selected_id
        .as_deref()
        .and_then(|id| {
            snap.grabber_projects
                .iter()
                .find(|p| p.config.project_id == id)
        })
        .cloned();
    let default_dir = snap.settings.download_dir.clone();
    drop(snap);

    let s = tr(lang);
    let g = s.grabber;

    let (wizard_key, initial_config) = match &selected_project {
        Some(proj) => (proj.config.project_id.clone(), proj.config.clone()),
        None => {
            let mut cfg = GrabberProjectConfigDto::default();
            cfg.target_dir = default_dir;
            ("new-project".to_string(), cfg)
        }
    };

    let view_btn_active = "inline-flex items-center gap-[5px] h-7 px-2.5 border-0 bg-primary text-primary-foreground text-xs font-semibold transition-colors";
    let view_btn_idle = "inline-flex items-center gap-[5px] h-7 px-2.5 border-0 bg-transparent text-muted-foreground text-xs transition-colors hover:text-foreground";
    let btn_subtle = "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        section { class: "flex-1 min-h-0 flex flex-col overflow-hidden px-[22px] pt-4 pb-3.5 gap-3", "data-testid": "view-grabber",
            div { class: "shrink-0 flex items-start justify-between gap-2.5 flex-wrap",
                div {
                    h2 { class: "m-0 mb-1 text-lg font-semibold", "{s.views.grabber_title}" }
                    p { class: "m-0 text-muted-foreground text-[12.5px]", "{s.views.grabber_desc}" }
                }
                div { class: "inline-flex items-center gap-[7px] flex-wrap",
                    if selected_project.is_some() {
                        div { class: "inline-flex rounded-(--radius) overflow-hidden border border-border bg-sidebar",
                            button {
                                r#type: "button",
                                class: if mode == GrabberMode::Wizard { view_btn_active } else { view_btn_idle },
                                "data-testid": "btn-grabber-mode-wizard",
                                onclick: move |_| state.write().ui.grabber_mode = GrabberMode::Wizard,
                                "{g.mode_wizard}"
                            }
                            button {
                                r#type: "button",
                                class: if mode == GrabberMode::Results { view_btn_active } else { view_btn_idle },
                                "data-testid": "btn-grabber-mode-results",
                                onclick: move |_| state.write().ui.grabber_mode = GrabberMode::Results,
                                "{g.mode_results}"
                            }
                        }
                    }
                    button {
                        r#type: "button",
                        class: btn_subtle,
                        "data-testid": "btn-grabber-new-project",
                        onclick: move |_| state.write().open_grabber_new(),
                        IconPlus { size: 14 }
                        span { "{g.new_project_btn}" }
                    }
                    button {
                        r#type: "button",
                        class: btn_subtle,
                        "data-testid": "btn-grabber-back-tasks",
                        onclick: move |_| state.write().ui.active_view = ActiveView::Tasks,
                        "{s.views.back_to_tasks}"
                    }
                }
            }

            match (mode, selected_project) {
                (GrabberMode::Results, Some(proj)) => rsx! {
                    GrabberResults {
                        key: "res-{proj.config.project_id}",
                        state,
                        ipc: ipc.clone(),
                        project: proj,
                    }
                },
                _ => rsx! {
                    GrabberWizard {
                        key: "wiz-{wizard_key}",
                        state,
                        ipc: ipc.clone(),
                        initial_config,
                    }
                },
            }
        }
    }
}
