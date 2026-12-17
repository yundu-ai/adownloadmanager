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

    let card_cls = "px-3.5 py-[13px] rounded-(--radius) border border-border bg-sidebar flex flex-col gap-2.5";
    let input_cls = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed";
    let input_num_cls = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num";
    let btn_sm = "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-border bg-card text-foreground text-xs font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_xs_danger = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-status-danger text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-danger-soft hover:border-status-danger/35 disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        div { class: "flex flex-col gap-3", "data-testid": "grabber-step-1",
            // Preset & Custom Templates Card
            div { class: card_cls, "data-testid": "grabber-templates-section",
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold", "{g.templates_heading}" }
                    span { class: "text-[11px] text-muted-foreground", "{g.templates_hint}" }
                }

                div { class: "grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-2",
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
                                    class: "px-[11px] py-2.5 rounded-(--radius) border border-border bg-card flex flex-col gap-[7px] transition-colors hover:border-primary",
                                    "data-testid": "grabber-tpl-{tid}",
                                    div { class: "flex items-center justify-between gap-2.5",
                                        span { class: "truncate text-[12.5px] font-semibold", title: "{display_name}", "{display_name}" }
                                        span {
                                            class: if is_builtin {
                                                "inline-flex items-center gap-1 shrink-0 text-[10px] font-semibold px-1.5 py-px rounded-full bg-muted text-muted-foreground"
                                            } else {
                                                "inline-flex items-center gap-1 shrink-0 text-[10px] font-semibold px-1.5 py-px rounded-full bg-accent-soft text-primary"
                                            },
                                            if is_builtin {
                                                IconLock { size: 10 }
                                                span { "{g.tpl_builtin_badge}" }
                                            } else {
                                                span { "{g.tpl_custom_badge}" }
                                            }
                                        }
                                    }
                                    if !summary.is_empty() {
                                        span { class: "truncate text-[11px] text-muted-foreground num", "{summary}" }
                                    }
                                    div { class: "flex items-center gap-1.5 mt-auto",
                                        button {
                                            r#type: "button",
                                            class: btn_xs,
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
                                            class: btn_xs_danger,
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
                div { class: "flex items-center gap-2 pt-1",
                    input {
                        class: "w-full min-w-0 h-7 px-[7px] rounded-(--radius) border border-input bg-background text-foreground text-xs transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
                        r#type: "text",
                        "data-testid": "input-new-tpl-name",
                        placeholder: "{g.tpl_save_placeholder}",
                        value: "{new_tpl_name}",
                        oninput: move |evt| new_tpl_name.set(evt.value()),
                    }
                    button {
                        r#type: "button",
                        class: btn_sm,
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
            div { class: card_cls,
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconShield { size: 15 }
                        span { "{g.project_basics_heading}" }
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.project_name_label}" }
                        input {
                            class: input_cls,
                            r#type: "text",
                            "data-testid": "input-grabber-name",
                            placeholder: "{g.project_name_placeholder}",
                            value: "{cfg.name}",
                            oninput: move |evt| draft.write().name = evt.value(),
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.start_url_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "url",
                            "data-testid": "input-grabber-start-url",
                            placeholder: "{g.start_url_placeholder}",
                            value: "{cfg.start_url}",
                            oninput: move |evt| draft.write().start_url = evt.value(),
                        }
                    }
                }

                label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-grabber-site-logins",
                        checked: cfg.use_site_logins,
                        onchange: move |evt| draft.write().use_site_logins = evt.checked(),
                    }
                    span { "{g.use_site_logins_label}" }
                }

                div { class: "flex flex-col gap-[5px] min-w-0", "data-testid": "grabber-cookie-section",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.cookie_header_label}" }
                    if is_redacted_cookie {
                        div { class: "flex items-center justify-between gap-2.5 px-2.5 py-2 rounded-(--radius) flex-wrap border border-status-ok/40 bg-accent-soft", "data-testid": "grabber-cookie-synced-badge",
                            span { class: "inline-flex items-center gap-1.5 text-xs font-semibold text-primary",
                                IconCheckCircle { size: 14 }
                                span { "{g.cookie_synced_badge}" }
                            }
                            div { class: "inline-flex items-center gap-[7px] flex-wrap",
                                button {
                                    r#type: "button",
                                    class: btn_xs,
                                    "data-testid": "btn-cookie-replace",
                                    onclick: move |_| {
                                        editing_cookie.set(true);
                                        draft.write().cookie_header = None;
                                    },
                                    "{g.cookie_replace_btn}"
                                }
                                button {
                                    r#type: "button",
                                    class: btn_xs_danger,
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
                        div { class: "flex items-center gap-1.5 w-full",
                            input {
                                class: "flex-1 min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num",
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
                                    class: btn_sm,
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
