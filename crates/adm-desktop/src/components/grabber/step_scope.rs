use adm_ipc::{GrabberDomainScope, GrabberProjectConfigDto};
use dioxus::prelude::*;

use crate::components::grabber::helpers::{format_pattern_list, parse_pattern_list};
use crate::i18n::tr;
use crate::icons::{IconGlobe, IconSliders};
use crate::state::DesktopState;

#[component]
pub fn StepScope(
    state: Signal<DesktopState>,
    mut draft: Signal<GrabberProjectConfigDto>,
) -> Element {
    let lang = state.read().ui.language;
    let g = tr(lang).grabber;
    let cfg = draft.read().clone();

    let dom_inc = format_pattern_list(&cfg.include_domain_patterns);
    let dom_exc = format_pattern_list(&cfg.exclude_domain_patterns);
    let path_inc = format_pattern_list(&cfg.include_path_patterns);
    let path_exc = format_pattern_list(&cfg.exclude_path_patterns);

    rsx! {
        div { class: "adm-sched-form", "data-testid": "grabber-step-3",
            // Depths & Domain Scope
            div { class: "adm-sched-card",
                div { class: "adm-sched-card-head",
                    span { class: "adm-sched-card-title",
                        IconGlobe { size: 15 }
                        span { "{g.depth_heading}" }
                    }
                }
                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.current_depth_label}" }
                        input {
                            class: "adm-input num",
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
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.external_depth_label}" }
                        input {
                            class: "adm-input num",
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

                div { class: "adm-field",
                    label { class: "adm-label", "{g.domain_scope_label}" }
                    div { class: "adm-chip-group",
                        for (scope, label, tid) in [
                            (GrabberDomainScope::SameHost, g.scope_same_host, "scope-same-host"),
                            (GrabberDomainScope::IncludeSubdomains, g.scope_subdomains, "scope-subdomains"),
                            (GrabberDomainScope::AllowExternalResources, g.scope_external, "scope-external"),
                        ] {
                            button {
                                key: "{tid}",
                                r#type: "button",
                                class: if cfg.domain_scope == scope { "adm-chip is-active" } else { "adm-chip" },
                                "data-testid": "{tid}",
                                onclick: move |_| draft.write().domain_scope = scope,
                                "{label}"
                            }
                        }
                    }
                }

                label { class: "adm-check-label",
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
            div { class: "adm-sched-card",
                div { class: "adm-sched-card-head",
                    span { class: "adm-sched-card-title", "{g.wildcards_heading}" }
                }
                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.domain_include_label}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            "data-testid": "input-domain-include",
                            placeholder: "*.example.org, cdn.example.org",
                            value: "{dom_inc}",
                            oninput: move |evt| {
                                draft.write().include_domain_patterns = parse_pattern_list(&evt.value());
                            },
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.domain_exclude_label}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            "data-testid": "input-domain-exclude",
                            placeholder: "ads.*, tracker.*",
                            value: "{dom_exc}",
                            oninput: move |evt| {
                                draft.write().exclude_domain_patterns = parse_pattern_list(&evt.value());
                            },
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.path_include_label}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            "data-testid": "input-path-include",
                            placeholder: "/docs/*, /assets/*",
                            value: "{path_inc}",
                            oninput: move |evt| {
                                draft.write().include_path_patterns = parse_pattern_list(&evt.value());
                            },
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.path_exclude_label}" }
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            "data-testid": "input-path-exclude",
                            placeholder: "/admin/*, */logout*",
                            value: "{path_exc}",
                            oninput: move |evt| {
                                draft.write().exclude_path_patterns = parse_pattern_list(&evt.value());
                            },
                        }
                    }
                }
                span { class: "adm-field-hint", "{g.wildcard_hint}" }
            }

            // Concurrency & Polite Delay
            div { class: "adm-sched-card",
                div { class: "adm-sched-card-head",
                    span { class: "adm-sched-card-title",
                        IconSliders { size: 15 }
                        span { "{g.politeness_heading}" }
                    }
                }
                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.max_concurrency_label}" }
                        input {
                            class: "adm-input num",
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
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.polite_delay_label}" }
                        input {
                            class: "adm-input num",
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
