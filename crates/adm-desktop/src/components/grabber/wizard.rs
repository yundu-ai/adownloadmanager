use adm_ipc::{GrabberProjectConfigDto, MessageBody};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::grabber::step_filters::StepFilters;
use crate::components::grabber::step_save::StepSave;
use crate::components::grabber::step_scope::StepScope;
use crate::components::grabber::step_start::StepStart;
use crate::i18n::tr;
use crate::icons::{IconAlertTriangle, IconPlay, IconSave};
use crate::state::{DesktopState, GrabberMode};

#[component]
pub fn GrabberWizard(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    initial_config: GrabberProjectConfigDto,
) -> Element {
    let draft = use_signal(move || initial_config);
    let error_msg = use_signal(|| Option::<String>::None);
    let busy = use_signal(|| false);

    let snap = state.read();
    let lang = snap.ui.language;
    let step = snap.ui.grabber_step.clamp(1, 4);
    drop(snap);

    let g = tr(lang).grabber;
    let steps = [
        (1u8, g.step1_title),
        (2u8, g.step2_title),
        (3u8, g.step3_title),
        (4u8, g.step4_title),
    ];

    let ipc_save = ipc.clone();
    let ipc_start = ipc.clone();
    let is_busy = *busy.read();
    let err_opt = error_msg.read().clone();

    rsx! {
        div { class: "adm-grab-wizard", "data-testid": "grabber-wizard",
            // 4-Step Progress Stepper
            div { class: "adm-grab-stepper", "data-testid": "grabber-stepper",
                for (num, label) in steps {
                    button {
                        key: "gstep-{num}",
                        r#type: "button",
                        class: if step == num {
                            "adm-grab-step-btn is-active"
                        } else if step > num {
                            "adm-grab-step-btn is-done"
                        } else {
                            "adm-grab-step-btn"
                        },
                        "data-testid": "wizard-step-btn-{num}",
                        onclick: move |_| state.write().ui.grabber_step = num,
                        span { class: "adm-grab-step-num num", "{num}" }
                        span { class: "adm-grab-step-label", "{label}" }
                    }
                }
            }

            // Active Step Content
            div { class: "adm-grab-step-body",
                if let Some(err) = err_opt {
                    div { class: "adm-batch-error", "data-testid": "grabber-wizard-error",
                        IconAlertTriangle { size: 14 }
                        span { "{err}" }
                    }
                }

                match step {
                    1 => rsx! { StepStart { state, ipc: ipc.clone(), draft } },
                    2 => rsx! { StepSave { state, draft } },
                    3 => rsx! { StepScope { state, draft } },
                    _ => rsx! { StepFilters { state, draft } },
                }
            }

            // Wizard Navigation & Save/Start Footer
            div { class: "adm-grab-step-footer",
                div { class: "adm-grab-footer-group",
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-subtle",
                        disabled: step <= 1,
                        "data-testid": "btn-grabber-prev",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ui.grabber_step = st.ui.grabber_step.saturating_sub(1).max(1);
                        },
                        "{g.prev_step}"
                    }
                    if step < 4 {
                        button {
                            r#type: "button",
                            class: "adm-btn adm-btn-subtle",
                            "data-testid": "btn-grabber-next",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.ui.grabber_step = (st.ui.grabber_step + 1).min(4);
                            },
                            "{g.next_step}"
                        }
                    }
                }

                div { class: "adm-grab-footer-group",
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-subtle",
                        disabled: is_busy,
                        "data-testid": "btn-grabber-save",
                        onclick: move |_| {
                            submit_grabber_project(
                                state,
                                draft,
                                error_msg,
                                busy,
                                ipc_save.clone(),
                                false,
                                g.err_invalid_start_url,
                                g.saved_notice,
                            );
                        },
                        IconSave { size: 14 }
                        span { "{g.save_project_btn}" }
                    }
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-primary",
                        disabled: is_busy,
                        "data-testid": "btn-grabber-save-and-start",
                        onclick: move |_| {
                            submit_grabber_project(
                                state,
                                draft,
                                error_msg,
                                busy,
                                ipc_start.clone(),
                                true,
                                g.err_invalid_start_url,
                                g.saved_notice,
                            );
                        },
                        IconPlay { size: 13 }
                        span { "{g.save_and_start_btn}" }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn submit_grabber_project(
    mut state: Signal<DesktopState>,
    draft: Signal<GrabberProjectConfigDto>,
    mut error_msg: Signal<Option<String>>,
    mut busy: Signal<bool>,
    ipc_handle: IpcHandle,
    start_immediately: bool,
    invalid_url_msg: &'static str,
    saved_notice: &'static str,
) {
    let cfg = draft.read().clone();
    let trimmed_url = cfg.start_url.trim().to_ascii_lowercase();
    if !(trimmed_url.starts_with("http://") || trimmed_url.starts_with("https://")) {
        error_msg.set(Some(invalid_url_msg.to_string()));
        state.write().ui.grabber_step = 1;
        return;
    }
    error_msg.set(None);
    busy.set(true);
    spawn(async move {
        match ipc_handle
            .request(MessageBody::SaveGrabberProject { config: cfg })
            .await
        {
            Ok(MessageBody::GrabberProjectUpdate { project }) => {
                let pid = project.config.project_id.clone();
                if start_immediately {
                    ipc_handle.send(MessageBody::StartGrabberProject {
                        project_id: pid.clone(),
                    });
                }
                let mut st = state.write();
                st.apply_message(MessageBody::GrabberProjectUpdate { project });
                if start_immediately {
                    st.open_grabber_project(pid, GrabberMode::Results, 4);
                } else {
                    st.ui.grabber_project_id = Some(pid);
                    st.ui.transient_notice = Some(saved_notice.to_string());
                }
            }
            Ok(MessageBody::Error { message, .. }) => {
                error_msg.set(Some(message));
            }
            Err(err) => {
                error_msg.set(Some(err));
            }
            _ => {}
        }
        busy.set(false);
    });
}
