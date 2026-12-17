use adm_ipc::{
    default_capture_extensions, default_excluded_domains, default_media_panel_extensions,
    AppSettings, MessageBody,
};
use dioxus::prelude::*;

use super::helpers::{
    format_list_comma, format_list_lines, parse_extensions_list, parse_list_tokens,
    pretty_site_rules_json, validate_site_rules_json, BYPASS_HOTKEY_PRESETS, FORCE_HOTKEY_PRESETS,
};
use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconCheck, IconFilm, IconFilter, IconRefresh, IconRotateCcw, IconUpload};
use crate::state::DesktopState;

#[component]
pub fn CaptureTab(
    state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
    ipc: IpcHandle,
) -> Element {
    let snap_state = state.read();
    let lang = snap_state.ui.language;
    let rules_version = snap_state.site_rules_version;
    let initial_rules_json = pretty_site_rules_json(&snap_state.site_rules);
    drop(snap_state);

    let t = tr(lang).settings;
    let snap = draft.read().clone();

    let mut rules_json = use_signal(move || initial_rules_json);
    let mut last_synced_ver = use_signal(move || rules_version);
    let mut rules_feedback = use_signal(|| Option::<(bool, String)>::None);

    use_effect(move || {
        let cur_ver = state.read().site_rules_version;
        if cur_ver != *last_synced_ver.peek() {
            let pretty = pretty_site_rules_json(&state.read().site_rules);
            rules_json.set(pretty);
            last_synced_ver.set(cur_ver);
        }
    });

    let validation = validate_site_rules_json(&rules_json.read());
    let json_valid = validation.is_ok();
    let json_count = validation.as_ref().map(|r| r.len()).unwrap_or(0);
    let json_err = validation.err().unwrap_or_default();

    let ipc_refresh = ipc.clone();
    let ipc_import = ipc.clone();

    let card = "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]";
    let card_title = "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]";
    let field = "flex flex-col gap-[5px] min-w-0";
    let lbl = "text-[11.5px] font-semibold text-muted-foreground";
    let hint = "text-[11px] text-muted-foreground";
    let chk_lbl = "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer";
    let inp = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let txt = "w-full min-w-0 px-[9px] py-[7px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] leading-[1.45] resize-y transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20";
    let chip_idle = "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent";
    let chip_active = "h-7 px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors";
    let btn_subtle_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_primary = "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:opacity-90 disabled:opacity-45 disabled:cursor-not-allowed";
    let status_ok = "inline-flex items-center gap-1.5 px-[9px] py-[5px] rounded-sm text-[11.5px] font-semibold bg-accent-soft text-status-ok";
    let status_err = "inline-flex items-center gap-1.5 px-[9px] py-[5px] rounded-sm text-[11.5px] font-semibold bg-danger-soft text-status-danger";

    rsx! {
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-capture",
            // 1. Auto-Capture Extensions & Excluded Domains / URL Path Wildcards
            section { class: card,
                h3 { class: card_title,
                    IconFilter { size: 15 }
                    span { "{t.sec_capture}" }
                }
                div { class: field,
                    div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                        label { class: lbl, "{t.lbl_capture_exts}" }
                        button {
                            class: btn_subtle_xs,
                            "data-testid": "btn-reset-capture-exts",
                            onclick: move |_| {
                                draft.write().capture_extensions = default_capture_extensions();
                            },
                            IconRotateCcw { size: 12 }
                            span { "{t.btn_reset_defaults}" }
                        }
                    }
                    textarea {
                        class: "{txt} num",
                        rows: "2",
                        "data-testid": "txt-capture-exts",
                        value: "{format_list_comma(&snap.capture_extensions)}",
                        onchange: move |evt| {
                            draft.write().capture_extensions = parse_extensions_list(&evt.value());
                        },
                        "{format_list_comma(&snap.capture_extensions)}"
                    }
                }

                div { class: field,
                    div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                        label { class: lbl, "{t.lbl_excluded_domains}" }
                        button {
                            class: btn_subtle_xs,
                            "data-testid": "btn-reset-excluded-domains",
                            onclick: move |_| {
                                draft.write().excluded_domains = default_excluded_domains();
                            },
                            IconRotateCcw { size: 12 }
                            span { "{t.btn_reset_defaults}" }
                        }
                    }
                    textarea {
                        class: "{txt} num",
                        rows: "3",
                        placeholder: "*.example.com\nhttps://host/path/*.bin",
                        "data-testid": "txt-excluded-domains",
                        value: "{format_list_lines(&snap.excluded_domains)}",
                        onchange: move |evt| {
                            draft.write().excluded_domains = parse_list_tokens(&evt.value());
                        },
                        "{format_list_lines(&snap.excluded_domains)}"
                    }
                    span { class: hint, "{t.hint_excluded_domains}" }
                }
            }

            // 2. Dual Customizable Capture Hotkeys
            section { class: card,
                h3 { class: card_title, "{t.sec_hotkeys}" }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_force_hotkey}" }
                        input {
                            class: "{inp} num",
                            r#type: "text",
                            "data-testid": "inp-force-hotkey",
                            value: "{snap.force_capture_hotkey}",
                            oninput: move |evt| draft.write().force_capture_hotkey = evt.value(),
                        }
                        div { class: "flex flex-wrap gap-1.5",
                            for &hk in FORCE_HOTKEY_PRESETS {
                                button {
                                    key: "fhk-{hk}",
                                    class: if snap.force_capture_hotkey.eq_ignore_ascii_case(hk) {
                                        chip_active
                                    } else {
                                        chip_idle
                                    },
                                    onclick: move |_| draft.write().force_capture_hotkey = hk.to_string(),
                                    "{hk}"
                                }
                            }
                        }
                    }

                    div { class: field,
                        label { class: lbl, "{t.lbl_bypass_hotkey}" }
                        input {
                            class: "{inp} num",
                            r#type: "text",
                            "data-testid": "inp-bypass-hotkey",
                            value: "{snap.bypass_capture_hotkey}",
                            oninput: move |evt| draft.write().bypass_capture_hotkey = evt.value(),
                        }
                        div { class: "flex flex-wrap gap-1.5",
                            for &hk in BYPASS_HOTKEY_PRESETS {
                                button {
                                    key: "bhk-{hk}",
                                    class: if snap.bypass_capture_hotkey.eq_ignore_ascii_case(hk) {
                                        chip_active
                                    } else {
                                        chip_idle
                                    },
                                    onclick: move |_| draft.write().bypass_capture_hotkey = hk.to_string(),
                                    "{hk}"
                                }
                            }
                        }
                    }
                }
                span { class: hint, "{t.hint_hotkeys}" }
            }

            // 3. Floating Media Panel Customization
            section { class: card, "data-testid": "sec-media-panel",
                h3 { class: card_title,
                    IconFilm { size: 15 }
                    span { "{t.sec_media_panel}" }
                }
                div { class: field,
                    div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                        label { class: lbl, "{t.lbl_media_exts}" }
                        button {
                            class: btn_subtle_xs,
                            onclick: move |_| {
                                draft.write().media_panel.custom_extensions = default_media_panel_extensions();
                            },
                            IconRotateCcw { size: 12 }
                            span { "{t.btn_reset_defaults}" }
                        }
                    }
                    input {
                        class: "{inp} num",
                        r#type: "text",
                        "data-testid": "inp-media-exts",
                        value: "{format_list_comma(&snap.media_panel.custom_extensions)}",
                        onchange: move |evt| {
                            draft.write().media_panel.custom_extensions = parse_extensions_list(&evt.value());
                        },
                    }
                    span { class: hint, "{t.hint_media_exts}" }
                }

                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_media_min_kb}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "0",
                            "data-testid": "inp-media-min-kb",
                            value: "{snap.media_panel.min_size_kb}",
                            oninput: move |evt| {
                                if let Ok(kb) = evt.value().parse::<u64>() {
                                    draft.write().media_panel.min_size_kb = kb;
                                }
                            },
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_media_excluded}" }
                        input {
                            class: "{inp} num",
                            r#type: "text",
                            placeholder: "ads.example.com, *.tracker.net",
                            "data-testid": "inp-media-excluded",
                            value: "{format_list_comma(&snap.media_panel.excluded_domains)}",
                            onchange: move |evt| {
                                draft.write().media_panel.excluded_domains = parse_list_tokens(&evt.value());
                            },
                        }
                    }
                }

                div { class: "flex flex-wrap gap-4",
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-capture-audio",
                            checked: snap.media_panel.capture_audio_players,
                            onchange: move |evt| {
                                draft.write().media_panel.capture_audio_players = evt.checked();
                            },
                        }
                        span { "{t.lbl_capture_audio}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-selection-bubble",
                            checked: snap.media_panel.show_selection_bubble,
                            onchange: move |evt| {
                                draft.write().media_panel.show_selection_bubble = evt.checked();
                            },
                        }
                        span { "{t.lbl_selection_bubble}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-auto-best-quality",
                            checked: snap.media_auto_best_quality,
                            onchange: move |evt| {
                                draft.write().media_auto_best_quality = evt.checked();
                            },
                        }
                        span { "{t.lbl_auto_best_quality}" }
                    }
                }
            }

            // 4. Declarative JSON Site Rules Hot-Import
            section { class: card, "data-testid": "sec-site-rules",
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    div {
                        h3 { class: card_title, "{t.sec_site_rules}" }
                        p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{t.sec_site_rules_desc}" }
                    }
                    div { class: "flex items-center gap-2",
                        span { class: "text-[11px] text-muted-foreground px-1.5 py-px rounded-full bg-muted shrink-0 num", "{t.site_rules_version_lbl} v{rules_version}" }
                        button {
                            class: btn_subtle_xs,
                            onclick: move |_| ipc_refresh.send(MessageBody::ListSiteRules),
                            IconRefresh { size: 12 }
                            span { "{t.btn_refresh}" }
                        }
                    }
                }

                textarea {
                    class: "w-full min-w-0 min-h-[170px] px-[9px] py-[7px] rounded-(--radius) border border-input bg-background text-foreground font-mono text-[11.5px] leading-[1.45] resize-y transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20",
                    "data-testid": "txt-site-rules-json",
                    value: "{rules_json}",
                    oninput: move |evt| {
                        rules_json.set(evt.value());
                        rules_feedback.set(None);
                    },
                    "{rules_json}"
                }

                div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                    if json_valid {
                        span { class: status_ok, "data-testid": "site-rules-valid-badge",
                            IconCheck { size: 13 }
                            span { "{t.site_rules_valid} ({json_count})" }
                        }
                    } else {
                        span { class: status_err, "data-testid": "site-rules-error-badge",
                            "{t.site_rules_invalid}: {json_err}"
                        }
                    }

                    button {
                        class: btn_primary,
                        disabled: !json_valid,
                        "data-testid": "btn-import-site-rules",
                        onclick: move |_| {
                            let payload = rules_json.read().clone();
                            let ipc_c = ipc_import.clone();
                            spawn(async move {
                                match ipc_c.request(MessageBody::ImportSiteRulesJson { json: payload }).await {
                                    Ok(MessageBody::SiteRulesList { version, rules }) => {
                                        rules_feedback.set(Some((
                                            true,
                                            format!("v{version} ({} rules)", rules.len()),
                                        )));
                                    }
                                    Ok(MessageBody::Error { message, .. }) => {
                                        rules_feedback.set(Some((false, message)));
                                    }
                                    Err(err) => {
                                        rules_feedback.set(Some((false, err)));
                                    }
                                    _ => {}
                                }
                            });
                        },
                        IconUpload { size: 14 }
                        span { "{t.btn_import_site_rules}" }
                    }
                }

                if let Some((ok, msg)) = rules_feedback.read().as_ref() {
                    div {
                        class: if *ok { status_ok } else { status_err },
                        "{msg}"
                    }
                }
            }
        }
    }
}
