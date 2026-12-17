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

    let btn_subtle = "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_primary = "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:brightness-95 disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        div { class: "flex-1 min-h-0 flex flex-col rounded-lg border border-border bg-card overflow-hidden", "data-testid": "grabber-wizard",
            // 4-Step Progress Stepper
            div { class: "shrink-0 grid grid-cols-4 gap-1.5 px-3 py-2.5 bg-sidebar border-b border-border", "data-testid": "grabber-stepper",
                for (num, label) in steps {
                    button {
                        key: "gstep-{num}",
                        r#type: "button",
                        class: if step == num {
                            "flex items-center gap-2 px-2.5 py-[7px] rounded-(--radius) border border-primary bg-accent-soft text-primary font-semibold text-left transition-colors"
                        } else if step > num {
                            "flex items-center gap-2 px-2.5 py-[7px] rounded-(--radius) border border-status-ok/45 bg-card text-foreground text-left transition-colors hover:bg-accent"
                        } else {
                            "flex items-center gap-2 px-2.5 py-[7px] rounded-(--radius) border border-border bg-card text-muted-foreground text-left transition-colors hover:bg-accent hover:text-foreground"
                        },
                        "data-testid": "wizard-step-btn-{num}",
                        onclick: move |_| state.write().ui.grabber_step = num,
                        span {
                            class: if step == num {
                                "w-[22px] h-[22px] rounded-full shrink-0 inline-flex items-center justify-center text-[11px] font-bold bg-primary text-primary-foreground num"
                            } else if step > num {
                                "w-[22px] h-[22px] rounded-full shrink-0 inline-flex items-center justify-center text-[11px] font-bold bg-status-ok text-primary-foreground num"
                            } else {
                                "w-[22px] h-[22px] rounded-full shrink-0 inline-flex items-center justify-center text-[11px] font-bold bg-muted text-muted-foreground num"
                            },
                            "{num}"
                        }
                        span { class: "truncate text-xs", "{label}" }
                    }
                }
            }

            // Active Step Content
            div { class: "flex-1 min-h-0 overflow-y-auto p-4 flex flex-col gap-3.5",
                if let Some(err) = err_opt {
                    div { class: "flex items-center gap-[7px] px-2.5 py-2 rounded-sm text-xs border border-status-danger/45 bg-danger-soft text-status-danger", "data-testid": "grabber-wizard-error",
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
            div { class: "shrink-0 flex items-center justify-between gap-2.5 px-3.5 py-2.5 bg-sidebar border-t border-border flex-wrap",
                div { class: "inline-flex items-center gap-[7px] flex-wrap",
                    button {
                        r#type: "button",
                        class: btn_subtle,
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
                            class: btn_subtle,
                            "data-testid": "btn-grabber-next",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.ui.grabber_step = (st.ui.grabber_step + 1).min(4);
                            },
                            "{g.next_step}"
                        }
                    }
                }

                div { class: "inline-flex items-center gap-[7px] flex-wrap",
                    button {
                        r#type: "button",
                        class: btn_subtle,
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
                        class: btn_primary,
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
