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

    rsx! {
        div { class: "adm-settings-pane", "data-testid": "settings-tab-download",
            // 1. Download Behavior, Conflict & Duplicate URL Policies
            section { class: "adm-settings-card",
                h3 { class: "adm-settings-card-title",
                    IconDownload { size: 15 }
                    span { "{t.sec_dl_behavior}" }
                }
                div { class: "adm-form-row-checks",
                    label { class: "adm-check-label",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-silent-mode",
                            checked: snap.silent_download_mode,
                            onchange: move |evt| draft.write().silent_download_mode = evt.checked(),
                        }
                        span { "{t.lbl_silent_mode}" }
                    }
                    label { class: "adm-check-label",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-setting-auto-progress",
                            checked: snap.auto_open_progress_window,
                            onchange: move |evt| draft.write().auto_open_progress_window = evt.checked(),
                        }
                        span { "{t.lbl_auto_progress}" }
                    }
                    label { class: "adm-check-label",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-os-notifications",
                            checked: snap.notifications_enabled,
                            onchange: move |evt| draft.write().notifications_enabled = evt.checked(),
                        }
                        span { "{t.lbl_os_notifications}" }
                    }
                }

                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_conflict_policy}" }
                        select {
                            class: "adm-select",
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

                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_duplicate_policy}" }
                        select {
                            class: "adm-select",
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

                div { class: "adm-field",
                    div { class: "adm-form-row-between",
                        label { class: "adm-label", "{t.lbl_user_agent}" }
                        button {
                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                            onclick: move |_| draft.write().default_user_agent = default_user_agent(),
                            IconRotateCcw { size: 12 }
                            span { "{t.btn_reset_defaults}" }
                        }
                    }
                    input {
                        class: "adm-input num",
                        r#type: "text",
                        "data-testid": "inp-user-agent",
                        value: "{snap.default_user_agent}",
                        oninput: move |evt| draft.write().default_user_agent = evt.value(),
                    }
                }
            }

            // 2. Offer Background Prefetch & Live Recording Caps
            section { class: "adm-settings-card",
                h3 { class: "adm-settings-card-title", "{t.sec_prefetch}" }
                div { class: "adm-form-grid-2",
                    div { class: "adm-field adm-field-check-align",
                        label { class: "adm-check-label",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-offer-prefetch",
                                checked: snap.offer_prefetch_enabled,
                                onchange: move |evt| draft.write().offer_prefetch_enabled = evt.checked(),
                            }
                            span { "{t.lbl_prefetch_enabled}" }
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_prefetch_max_mb}" }
                        input {
                            class: "adm-input num",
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

                div { class: "adm-settings-divider" }
                h3 { class: "adm-settings-card-title", "{t.sec_live_caps}" }
                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_live_max_hours}" }
                        input {
                            class: "adm-input num",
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
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.lbl_live_max_gb}" }
                        input {
                            class: "adm-input num",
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
                span { class: "adm-field-hint", "{t.hint_zero_unlimited}" }
            }

            // 3. Independent Temp Download Directory & Timestamp Controls
            section { class: "adm-settings-card", "data-testid": "sec-temp-and-timestamps",
                h3 { class: "adm-settings-card-title",
                    IconFolder { size: 15 }
                    span { "{t.sec_storage_time}" }
                }
                div { class: "adm-field",
                    label { class: "adm-label", "{t.lbl_temp_dir}" }
                    div { class: "adm-input-row",
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            "data-testid": "inp-temp-download-dir",
                            value: "{snap.temp_download_dir}",
                            oninput: move |evt| draft.write().temp_download_dir = evt.value(),
                        }
                        button {
                            class: "adm-btn adm-btn-subtle",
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
                                class: "adm-btn adm-btn-subtle",
                                "data-testid": "btn-clear-temp-dir",
                                onclick: move |_| draft.write().temp_download_dir.clear(),
                                "{t.btn_clear}"
                            }
                        }
                    }
                    span { class: "adm-field-hint", "{t.hint_temp_dir}" }
                }

                div { class: "adm-form-row-checks",
                    label { class: "adm-check-label",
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
                    label { class: "adm-check-label",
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
            section { class: "adm-settings-card", "data-testid": "sec-antivirus",
                h3 { class: "adm-settings-card-title",
                    IconShield { size: 15 }
                    span { "{t.sec_antivirus}" }
                }
                label { class: "adm-check-label",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-post-process-enabled",
                        checked: snap.post_process_enabled,
                        onchange: move |evt| draft.write().post_process_enabled = evt.checked(),
                    }
                    span { "{t.lbl_post_process_enabled}" }
                }

                div { class: "adm-field",
                    label { class: "adm-label", "{t.lbl_av_presets}" }
                    if av_presets.is_empty() {
                        span { class: "adm-field-hint", "{t.av_presets_empty}" }
                    } else {
                        div { class: "adm-av-presets", "data-testid": "av-presets-list",
                            for preset in av_presets.into_iter() {
                                {
                                    let preset_id = preset.id.clone();
                                    let preset_name = preset.name.clone();
                                    let cmd_tpl = build_antivirus_command(&preset);
                                    rsx! {
                                        button {
                                            key: "av-{preset_id}",
                                            class: "adm-chip",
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

                div { class: "adm-field",
                    label { class: "adm-label", "{t.lbl_post_process_cmd}" }
                    input {
                        class: "adm-input num",
                        r#type: "text",
                        placeholder: "{cmd_placeholder}",
                        "data-testid": "inp-post-process-cmd",
                        value: "{snap.post_process_command}",
                        oninput: move |evt| draft.write().post_process_command = evt.value(),
                    }
                    span { class: "adm-field-hint", "{t.hint_post_process_placeholders}" }
                }
            }
        }
    }
}
