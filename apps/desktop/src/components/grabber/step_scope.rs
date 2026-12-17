use adm_ipc::{GrabberDomainScope, GrabberProjectConfigDto};
use dioxus::prelude::*;

use crate::components::grabber::helpers::{
    format_pattern_list, parse_pattern_list, should_sync_pattern_buffer,
};
use crate::i18n::tr;
use crate::icons::{IconGlobe, IconSliders};
use crate::state::DesktopState;

#[component]
pub fn StepScope(
    state: Signal<DesktopState>,
    mut draft: Signal<GrabberProjectConfigDto>,
) -> Element {
    let initial = draft.peek().clone();
    let mut dom_inc_buf = use_signal(move || format_pattern_list(&initial.include_domain_patterns));
    let mut dom_exc_buf = use_signal(move || format_pattern_list(&initial.exclude_domain_patterns));
    let mut path_inc_buf = use_signal(move || format_pattern_list(&initial.include_path_patterns));
    let mut path_exc_buf = use_signal(move || format_pattern_list(&initial.exclude_path_patterns));

    let lang = state.read().ui.language;
    let g = tr(lang).grabber;
    let cfg = draft.read().clone();

    if should_sync_pattern_buffer(&dom_inc_buf.peek(), &cfg.include_domain_patterns) {
        dom_inc_buf.set(format_pattern_list(&cfg.include_domain_patterns));
    }
    if should_sync_pattern_buffer(&dom_exc_buf.peek(), &cfg.exclude_domain_patterns) {
        dom_exc_buf.set(format_pattern_list(&cfg.exclude_domain_patterns));
    }
    if should_sync_pattern_buffer(&path_inc_buf.peek(), &cfg.include_path_patterns) {
        path_inc_buf.set(format_pattern_list(&cfg.include_path_patterns));
    }
    if should_sync_pattern_buffer(&path_exc_buf.peek(), &cfg.exclude_path_patterns) {
        path_exc_buf.set(format_pattern_list(&cfg.exclude_path_patterns));
    }

    let card_cls = "px-3.5 py-[13px] rounded-(--radius) border border-border bg-sidebar flex flex-col gap-2.5";
    let input_num_cls = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num";
    let chip_active = "h-7 px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors";
    let chip_idle = "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent";

    rsx! {
        div { class: "flex flex-col gap-3", "data-testid": "grabber-step-3",
            // Depths & Domain Scope
            div { class: card_cls,
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconGlobe { size: 15 }
                        span { "{g.depth_heading}" }
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.current_depth_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "number",
                            min: "1",
                            max: "5",
                            "data-testid": "input-grabber-max-depth",
                            value: "{cfg.max_depth}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().trim().parse::<u8>() {
                                    draft.write().max_depth = v.clamp(1, 5);
                                }
                            },
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.external_depth_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "number",
                            min: "0",
                            max: "3",
                            "data-testid": "input-grabber-ext-depth",
                            value: "{cfg.external_max_depth}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().trim().parse::<u8>() {
                                    draft.write().external_max_depth = v.min(3);
                                }
                            },
                        }
                    }
                }

                div { class: "flex flex-col gap-[5px] min-w-0",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.domain_scope_label}" }
                    div { class: "flex flex-wrap gap-1.5",
                        for (scope, label, tid) in [
                            (GrabberDomainScope::SameHost, g.scope_same_host, "scope-same-host"),
                            (GrabberDomainScope::IncludeSubdomains, g.scope_subdomains, "scope-subdomains"),
                            (GrabberDomainScope::AllowExternalResources, g.scope_external, "scope-external"),
                        ] {
                            button {
                                key: "{tid}",
                                r#type: "button",
                                class: if cfg.domain_scope == scope { chip_active } else { chip_idle },
                                "data-testid": "{tid}",
                                onclick: move |_| draft.write().domain_scope = scope,
                                "{label}"
                            }
                        }
                    }
                }

                label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-forbid-parent",
                        checked: cfg.forbid_parent_directory,
                        onchange: move |evt| draft.write().forbid_parent_directory = evt.checked(),
                    }
                    span { "{g.forbid_parent_label}" }
                }
            }

            // Domain & Path Wildcards
            div { class: card_cls,
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold", "{g.wildcards_heading}" }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.domain_include_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "text",
                            "data-testid": "input-domain-include",
                            placeholder: "*.example.org, cdn.example.org",
                            value: "{dom_inc_buf}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                dom_inc_buf.set(raw.clone());
                                draft.write().include_domain_patterns = parse_pattern_list(&raw);
                            },
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.domain_exclude_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "text",
                            "data-testid": "input-domain-exclude",
                            placeholder: "ads.*, tracker.*",
                            value: "{dom_exc_buf}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                dom_exc_buf.set(raw.clone());
                                draft.write().exclude_domain_patterns = parse_pattern_list(&raw);
                            },
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.path_include_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "text",
                            "data-testid": "input-path-include",
                            placeholder: "/docs/*, /assets/*",
                            value: "{path_inc_buf}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                path_inc_buf.set(raw.clone());
                                draft.write().include_path_patterns = parse_pattern_list(&raw);
                            },
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.path_exclude_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "text",
                            "data-testid": "input-path-exclude",
                            placeholder: "/admin/*, */logout*",
                            value: "{path_exc_buf}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                path_exc_buf.set(raw.clone());
                                draft.write().exclude_path_patterns = parse_pattern_list(&raw);
                            },
                        }
                    }
                }
                span { class: "text-[11px] text-muted-foreground", "{g.wildcard_hint}" }
            }

            // Concurrency & Polite Delay
            div { class: card_cls,
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconSliders { size: 15 }
                        span { "{g.politeness_heading}" }
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.max_concurrency_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "number",
                            min: "1",
                            max: "8",
                            "data-testid": "input-grabber-concurrency",
                            value: "{cfg.max_concurrency}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().trim().parse::<usize>() {
                                    draft.write().max_concurrency = v.clamp(1, 8);
                                }
                            },
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.polite_delay_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "number",
                            min: "0",
                            step: "50",
                            "data-testid": "input-grabber-delay",
                            value: "{cfg.polite_delay_ms}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().trim().parse::<u64>() {
                                    draft.write().polite_delay_ms = v;
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}
