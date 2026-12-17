use adm_ipc::{default_user_agent, AppSettings, ConflictPolicy, DuplicateUrlPolicy};
use dioxus::prelude::*;
use std::path::Path;

use super::helpers::build_antivirus_command;
use crate::i18n::tr;
use crate::icons::{IconDownload, IconFolder, IconRotateCcw, IconShield};
use crate::state::DesktopState;
use crate::window_ops::pick_directory;

#[component]
pub fn DownloadTab(
    state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
) -> Element {
    let snap_state = state.read();
    let lang = snap_state.ui.language;
    let av_presets = snap_state
        .diagnostics
        .as_ref()
        .map(|d| d.antivirus_presets.clone())
        .unwrap_or_default();
    drop(snap_state);

    let s = tr(lang);
    let t = s.settings;
    let snap = draft.read().clone();
    let cmd_placeholder = r#"clamscan --no-summary "{file}""#;

    let conflict_str = match snap.conflict_policy {
        ConflictPolicy::AutoRename => "auto_rename",
        ConflictPolicy::Overwrite => "overwrite",
        ConflictPolicy::Skip => "skip",
        ConflictPolicy::Ask => "ask",
    };
    let dup_str = match snap.duplicate_url_policy {
        DuplicateUrlPolicy::Ask => "ask",
        DuplicateUrlPolicy::Overwrite => "overwrite",
        DuplicateUrlPolicy::AutoRename => "auto_rename",
        DuplicateUrlPolicy::OpenExisting => "open_existing",
        DuplicateUrlPolicy::Skip => "skip",
    };

    let card = "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]";
    let card_title = "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]";
    let field = "flex flex-col gap-[5px] min-w-0";
    let lbl = "text-[11.5px] font-semibold text-muted-foreground";
    let hint = "text-[11px] text-muted-foreground";
    let chk_lbl = "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer";
    let inp = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let inp_flex = "flex-1 min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let btn_subtle = "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_subtle_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let chip = "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent";

    rsx! {
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-download",
            // 1. Download Behavior, Conflict & Duplicate URL Policies
            section { class: card,
                h3 { class: card_title,
                    IconDownload { size: 15 }
                    span { "{t.sec_dl_behavior}" }
                }
                div { class: "flex flex-wrap gap-4",
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-silent-mode",
                            checked: snap.silent_download_mode,
                            onchange: move |evt| draft.write().silent_download_mode = evt.checked(),
                        }
                        span { "{t.lbl_silent_mode}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-setting-auto-progress",
                            checked: snap.auto_open_progress_window,
                            onchange: move |evt| draft.write().auto_open_progress_window = evt.checked(),
                        }
                        span { "{t.lbl_auto_progress}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-os-notifications",
                            checked: snap.notifications_enabled,
                            onchange: move |evt| draft.write().notifications_enabled = evt.checked(),
                        }
                        span { "{t.lbl_os_notifications}" }
                    }
                }

                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_conflict_policy}" }
                        select {
                            class: inp,
                            "data-testid": "sel-conflict-policy",
                            value: "{conflict_str}",
                            onchange: move |evt| {
                                draft.write().conflict_policy = match evt.value().as_str() {
                                    "overwrite" => ConflictPolicy::Overwrite,
                                    "skip" => ConflictPolicy::Skip,
                                    "ask" => ConflictPolicy::Ask,
                                    _ => ConflictPolicy::AutoRename,
                                };
                            },
                            option { value: "auto_rename", "{t.conflict_auto_rename}" }
                            option { value: "overwrite", "{t.conflict_overwrite}" }
                            option { value: "skip", "{t.conflict_skip}" }
                            option { value: "ask", "{t.conflict_ask}" }
                        }
                    }

                    div { class: field,
                        label { class: lbl, "{t.lbl_duplicate_policy}" }
                        select {
                            class: inp,
                            "data-testid": "sel-duplicate-policy",
                            value: "{dup_str}",
                            onchange: move |evt| {
                                draft.write().duplicate_url_policy = match evt.value().as_str() {
                                    "overwrite" => DuplicateUrlPolicy::Overwrite,
                                    "auto_rename" => DuplicateUrlPolicy::AutoRename,
                                    "open_existing" => DuplicateUrlPolicy::OpenExisting,
                                    "skip" => DuplicateUrlPolicy::Skip,
                                    _ => DuplicateUrlPolicy::Ask,
                                };
                            },
                            option { value: "ask", "{t.dup_ask}" }
                            option { value: "overwrite", "{t.dup_overwrite}" }
                            option { value: "auto_rename", "{t.dup_auto_rename}" }
                            option { value: "open_existing", "{t.dup_open_existing}" }
                            option { value: "skip", "{t.dup_skip}" }
                        }
                    }
                }

                div { class: field,
                    div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                        label { class: lbl, "{t.lbl_user_agent}" }
                        button {
                            class: btn_subtle_xs,
                            onclick: move |_| draft.write().default_user_agent = default_user_agent(),
                            IconRotateCcw { size: 12 }
                            span { "{t.btn_reset_defaults}" }
                        }
                    }
                    input {
                        class: "{inp} num",
                        r#type: "text",
                        "data-testid": "inp-user-agent",
                        value: "{snap.default_user_agent}",
                        oninput: move |evt| draft.write().default_user_agent = evt.value(),
                    }
                }
            }

            // 2. Offer Background Prefetch & Live Recording Caps
            section { class: card,
                h3 { class: card_title, "{t.sec_prefetch}" }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "{field} justify-end pb-[5px]",
                        label { class: chk_lbl,
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-offer-prefetch",
                                checked: snap.offer_prefetch_enabled,
                                onchange: move |evt| draft.write().offer_prefetch_enabled = evt.checked(),
                            }
                            span { "{t.lbl_prefetch_enabled}" }
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_prefetch_max_mb}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "1",
                            max: "1024",
                            "data-testid": "inp-offer-prefetch-mb",
                            value: "{snap.offer_prefetch_max_mb}",
                            oninput: move |evt| {
                                if let Ok(mb) = evt.value().parse::<u64>() {
                                    draft.write().offer_prefetch_max_mb = mb.clamp(1, 1024);
                                }
                            },
                        }
                    }
                }

                div { class: "h-px bg-border my-0.5" }
                h3 { class: card_title, "{t.sec_live_caps}" }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_live_max_hours}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "0",
                            "data-testid": "inp-live-max-hours",
                            value: "{snap.live_recording_max_hours}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().parse::<u64>() {
                                    draft.write().live_recording_max_hours = v;
                                }
                            },
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_live_max_gb}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "0",
                            "data-testid": "inp-live-max-gb",
                            value: "{snap.live_recording_max_gb}",
                            oninput: move |evt| {
                                if let Ok(v) = evt.value().parse::<u64>() {
                                    draft.write().live_recording_max_gb = v;
                                }
                            },
                        }
                    }
                }
                span { class: hint, "{t.hint_zero_unlimited}" }
            }

            // 3. Independent Temp Download Directory & Timestamp Controls
            section { class: card, "data-testid": "sec-temp-and-timestamps",
                h3 { class: card_title,
                    IconFolder { size: 15 }
                    span { "{t.sec_storage_time}" }
                }
                div { class: field,
                    label { class: lbl, "{t.lbl_temp_dir}" }
                    div { class: "flex items-center gap-1.5 w-full",
                        input {
                            class: "{inp_flex} num",
                            r#type: "text",
                            "data-testid": "inp-temp-download-dir",
                            value: "{snap.temp_download_dir}",
                            oninput: move |evt| draft.write().temp_download_dir = evt.value(),
                        }
                        button {
                            class: btn_subtle,
                            onclick: move |_| {
                                let cur = draft.read().temp_download_dir.clone();
                                let init = (!cur.trim().is_empty()).then(|| Path::new(cur.trim()));
                                if let Some(picked) = pick_directory(init) {
                                    draft.write().temp_download_dir = picked.display().to_string();
                                }
                            },
                            "{t.btn_browse}"
                        }
                        if !snap.temp_download_dir.trim().is_empty() {
                            button {
                                class: btn_subtle,
                                "data-testid": "btn-clear-temp-dir",
                                onclick: move |_| draft.write().temp_download_dir.clear(),
                                "{t.btn_clear}"
                            }
                        }
                    }
                    span { class: hint, "{t.hint_temp_dir}" }
                }

                div { class: "flex flex-wrap gap-4",
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-ignore-server-mtime",
                            checked: snap.ignore_server_mtime_on_resume,
                            onchange: move |evt| {
                                draft.write().ignore_server_mtime_on_resume = evt.checked();
                            },
                        }
                        span { "{t.lbl_ignore_mtime}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-set-file-mtime",
                            checked: snap.set_file_mtime_from_server,
                            onchange: move |evt| {
                                draft.write().set_file_mtime_from_server = evt.checked();
                            },
                        }
                        span { "{t.lbl_set_mtime}" }
                    }
                }
            }

            // 4. Antivirus & Post-Processing Command
            section { class: card, "data-testid": "sec-antivirus",
                h3 { class: card_title,
                    IconShield { size: 15 }
                    span { "{t.sec_antivirus}" }
                }
                label { class: chk_lbl,
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-post-process-enabled",
                        checked: snap.post_process_enabled,
                        onchange: move |evt| draft.write().post_process_enabled = evt.checked(),
                    }
                    span { "{t.lbl_post_process_enabled}" }
                }

                div { class: field,
                    label { class: lbl, "{t.lbl_av_presets}" }
                    if av_presets.is_empty() {
                        span { class: hint, "{t.av_presets_empty}" }
                    } else {
                        div { class: "flex flex-wrap gap-[7px]", "data-testid": "av-presets-list",
                            for preset in av_presets.into_iter() {
                                {
                                    let preset_id = preset.id.clone();
                                    let preset_name = preset.name.clone();
                                    let cmd_tpl = build_antivirus_command(&preset);
                                    rsx! {
                                        button {
                                            key: "av-{preset_id}",
                                            class: chip,
                                            "data-testid": "btn-av-preset-{preset_id}",
                                            title: "{cmd_tpl}",
                                            onclick: move |_| {
                                                let mut d = draft.write();
                                                d.post_process_enabled = true;
                                                d.post_process_command = cmd_tpl.clone();
                                            },
                                            "{preset_name}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: field,
                    label { class: lbl, "{t.lbl_post_process_cmd}" }
                    input {
                        class: "{inp} num",
                        r#type: "text",
                        placeholder: "{cmd_placeholder}",
                        "data-testid": "inp-post-process-cmd",
                        value: "{snap.post_process_command}",
                        oninput: move |evt| draft.write().post_process_command = evt.value(),
                    }
                    span { class: hint, "{t.hint_post_process_placeholders}" }
                }
            }
        }
    }
}
