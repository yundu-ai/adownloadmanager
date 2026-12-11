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

    rsx! {
        section { class: "adm-grab-page", "data-testid": "view-grabber",
            div { class: "adm-grab-header",
                div {
                    h2 { class: "adm-overview-title", "{s.views.grabber_title}" }
                    p { class: "adm-overview-desc", "{s.views.grabber_desc}" }
                }
                div { class: "adm-grab-header-actions",
                    if selected_project.is_some() {
                        div { class: "adm-grab-view-switch",
                            button {
                                r#type: "button",
                                class: if mode == GrabberMode::Wizard { "adm-grab-view-btn is-active" } else { "adm-grab-view-btn" },
                                "data-testid": "btn-grabber-mode-wizard",
                                onclick: move |_| state.write().ui.grabber_mode = GrabberMode::Wizard,
                                "{g.mode_wizard}"
                            }
                            button {
                                r#type: "button",
                                class: if mode == GrabberMode::Results { "adm-grab-view-btn is-active" } else { "adm-grab-view-btn" },
                                "data-testid": "btn-grabber-mode-results",
                                onclick: move |_| state.write().ui.grabber_mode = GrabberMode::Results,
                                "{g.mode_results}"
                            }
                        }
                    }
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-subtle",
                        "data-testid": "btn-grabber-new-project",
                        onclick: move |_| state.write().open_grabber_new(),
                        IconPlus { size: 14 }
                        span { "{g.new_project_btn}" }
                    }
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-subtle",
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
