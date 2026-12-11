use adm_ipc::{GrabberProjectConfigDto, GrabberTemplateDto, MessageBody, REDACTED_SECRET};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::grabber::helpers::{
    apply_template_to_draft, effective_grabber_templates, localize_template_name,
    template_config_json_from_draft, template_summary,
};
use crate::i18n::tr;
use crate::icons::{IconCheckCircle, IconLock, IconSave, IconShield, IconTrash, IconX};
use crate::state::DesktopState;

#[component]
pub fn StepStart(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    mut draft: Signal<GrabberProjectConfigDto>,
) -> Element {
    let mut new_tpl_name = use_signal(String::new);
    let mut editing_cookie = use_signal(|| false);

    let snap = state.read();
    let lang = snap.ui.language;
    let templates = effective_grabber_templates(&snap.grabber_templates);
    drop(snap);

    let g = tr(lang).grabber;
    let cfg = draft.read().clone();
    let is_redacted_cookie =
        cfg.cookie_header.as_deref() == Some(REDACTED_SECRET) && !*editing_cookie.read();
    let cookie_input_val = if is_redacted_cookie {
        String::new()
    } else {
        cfg.cookie_header.clone().unwrap_or_default()
    };

    let ipc_save_tpl = ipc.clone();

    rsx! {
        div { class: "adm-sched-form", "data-testid": "grabber-step-1",
            // Preset & Custom Templates Card
            div { class: "adm-sched-card", "data-testid": "grabber-templates-section",
                div { class: "adm-sched-card-head",
                    span { class: "adm-sched-card-title", "{g.templates_heading}" }
                    span { class: "adm-field-hint", "{g.templates_hint}" }
                }

                div { class: "adm-grab-templates-grid",
                    for tpl in templates.into_iter() {
                        {
                            let tid = tpl.template_id.clone();
                            let tid_del = tid.clone();
                            let is_builtin = tpl.is_builtin;
                            let display_name = localize_template_name(&tpl, lang);
                            let summary = template_summary(&tpl);
                            let tpl_for_apply = tpl.clone();
                            let ipc_del = ipc.clone();

                            rsx! {
                                div {
                                    key: "tpl-{tid}",
                                    class: "adm-grab-tpl-card",
                                    "data-testid": "grabber-tpl-{tid}",
                                    div { class: "adm-grab-tpl-head",
                                        span { class: "adm-grab-tpl-name", title: "{display_name}", "{display_name}" }
                                        span {
                                            class: if is_builtin { "adm-grab-tpl-badge" } else { "adm-grab-tpl-badge is-custom" },
                                            if is_builtin {
                                                IconLock { size: 10 }
                                                span { "{g.tpl_builtin_badge}" }
                                            } else {
                                                span { "{g.tpl_custom_badge}" }
                                            }
                                        }
                                    }
                                    if !summary.is_empty() {
                                        span { class: "adm-grab-tpl-meta num", "{summary}" }
                                    }
                                    div { class: "adm-grab-tpl-actions",
                                        button {
                                            r#type: "button",
                                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                                            "data-testid": "btn-apply-tpl-{tid}",
                                            onclick: move |_| {
                                                let current = draft.read().clone();
                                                match apply_template_to_draft(&current, &tpl_for_apply) {
                                                    Ok(next) => {
                                                        draft.set(next);
                                                        state.write().ui.transient_notice = Some(format!(
                                                            "{}: {}",
                                                            g.tpl_applied_notice,
                                                            localize_template_name(&tpl_for_apply, lang)
                                                        ));
                                                    }
                                                    Err(err) => {
                                                        state.write().ui.transient_notice = Some(err);
                                                    }
                                                }
                                            },
                                            IconCheckCircle { size: 12 }
                                            span { "{g.tpl_apply_btn}" }
                                        }
                                        button {
                                            r#type: "button",
                                            class: "adm-btn adm-btn-subtle adm-btn-xs adm-btn-danger-ghost",
                                            disabled: is_builtin,
                                            title: if is_builtin { g.tpl_locked_hint } else { g.tpl_delete_btn },
                                            "data-testid": "btn-delete-tpl-{tid}",
                                            onclick: move |_| {
                                                if !is_builtin {
                                                    ipc_del.send(MessageBody::DeleteGrabberTemplate {
                                                        template_id: tid_del.clone(),
                                                    });
                                                }
                                            },
                                            if is_builtin {
                                                IconLock { size: 11 }
                                            } else {
                                                IconTrash { size: 11 }
                                            }
                                            span { "{g.tpl_delete_btn}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Save Current Configuration as Custom Template
                div { class: "adm-grab-tpl-save-row",
                    input {
                        class: "adm-input adm-input-sm",
                        r#type: "text",
                        "data-testid": "input-new-tpl-name",
                        placeholder: "{g.tpl_save_placeholder}",
                        value: "{new_tpl_name}",
                        oninput: move |evt| new_tpl_name.set(evt.value()),
                    }
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-subtle adm-btn-sm",
                        disabled: new_tpl_name.read().trim().is_empty(),
                        "data-testid": "btn-save-template",
                        onclick: move |_| {
                            let name = new_tpl_name.read().trim().to_string();
                            if name.is_empty() {
                                return;
                            }
                            let current = draft.read().clone();
                            match template_config_json_from_draft(&current) {
                                Ok(config_json) => {
                                    ipc_save_tpl.send(MessageBody::SaveGrabberTemplate {
                                        template: GrabberTemplateDto {
                                            template_id: String::new(),
                                            name,
                                            is_builtin: false,
                                            config_json,
                                            updated_at: 0,
                                        },
                                    });
                                    new_tpl_name.set(String::new());
                                    state.write().ui.transient_notice =
                                        Some(g.tpl_saved_notice.to_string());
                                }
                                Err(err) => {
                                    state.write().ui.transient_notice = Some(err);
                                }
                            }
                        },
                        IconSave { size: 13 }
                        span { "{g.tpl_save_btn}" }
                    }
                }
            }

            // Start Page & Authentication Card
            div { class: "adm-sched-card",
                div { class: "adm-sched-card-head",
                    span { class: "adm-sched-card-title",
                        IconShield { size: 15 }
                        span { "{g.project_basics_heading}" }
                    }
                }
                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.project_name_label}" }
                        input {
                            class: "adm-input",
                            r#type: "text",
                            "data-testid": "input-grabber-name",
                            placeholder: "{g.project_name_placeholder}",
                            value: "{cfg.name}",
                            oninput: move |evt| draft.write().name = evt.value(),
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.start_url_label}" }
                        input {
                            class: "adm-input num",
                            r#type: "url",
                            "data-testid": "input-grabber-start-url",
                            placeholder: "{g.start_url_placeholder}",
                            value: "{cfg.start_url}",
                            oninput: move |evt| draft.write().start_url = evt.value(),
                        }
                    }
                }

                label { class: "adm-check-label",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-grabber-site-logins",
                        checked: cfg.use_site_logins,
                        onchange: move |evt| draft.write().use_site_logins = evt.checked(),
                    }
                    span { "{g.use_site_logins_label}" }
                }

                div { class: "adm-field", "data-testid": "grabber-cookie-section",
                    label { class: "adm-label", "{g.cookie_header_label}" }
                    if is_redacted_cookie {
                        div { class: "adm-grab-cookie-status", "data-testid": "grabber-cookie-synced-badge",
                            span { class: "adm-grab-cookie-badge",
                                IconCheckCircle { size: 14 }
                                span { "{g.cookie_synced_badge}" }
                            }
                            div { class: "adm-grab-footer-group",
                                button {
                                    r#type: "button",
                                    class: "adm-btn adm-btn-subtle adm-btn-xs",
                                    "data-testid": "btn-cookie-replace",
                                    onclick: move |_| {
                                        editing_cookie.set(true);
                                        draft.write().cookie_header = None;
                                    },
                                    "{g.cookie_replace_btn}"
                                }
                                button {
                                    r#type: "button",
                                    class: "adm-btn adm-btn-subtle adm-btn-xs adm-btn-danger-ghost",
                                    "data-testid": "btn-cookie-clear",
                                    onclick: move |_| {
                                        editing_cookie.set(false);
                                        draft.write().cookie_header = None;
                                    },
                                    IconX { size: 12 }
                                    span { "{g.cookie_clear_btn}" }
                                }
                            }
                        }
                    } else {
                        div { class: "adm-input-row",
                            input {
                                class: "adm-input num",
                                r#type: "text",
                                "data-testid": "input-grabber-cookie",
                                placeholder: "{g.cookie_placeholder}",
                                value: "{cookie_input_val}",
                                oninput: move |evt| {
                                    let val = evt.value();
                                    draft.write().cookie_header =
                                        (!val.trim().is_empty()).then_some(val);
                                },
                            }
                            if cfg.cookie_header.is_some() {
                                button {
                                    r#type: "button",
                                    class: "adm-btn adm-btn-subtle adm-btn-sm",
                                    "data-testid": "btn-cookie-clear",
                                    onclick: move |_| {
                                        editing_cookie.set(false);
                                        draft.write().cookie_header = None;
                                    },
                                    "{g.cookie_clear_btn}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
