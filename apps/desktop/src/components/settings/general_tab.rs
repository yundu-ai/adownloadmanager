use adm_ipc::AppSettings;
use dioxus::prelude::*;
use std::path::Path;

use super::helpers::{normalize_hex_accent, ACCENT_PRESETS, FONT_PRESETS};
use super::LocalWindowPrefs;
use crate::components::dialogs::update_modal::trigger_manual_update_check;
use crate::format::format_local_timestamp;
use crate::i18n::{tr, Language};
use crate::icons::{IconCheckCircle, IconFolder, IconPalette, IconRefresh};
use crate::prefs::{DensityMode, ThemeMode, VisualPreset};
use crate::state::{ActiveDialog, DesktopState};
use crate::updater::{UpdateCheckStatus, CURRENT_VERSION};
use crate::window_ops::pick_directory;

#[component]
pub fn GeneralTab(
    mut state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
    mut draft_local: Signal<LocalWindowPrefs>,
) -> Element {
    let lang = state.read().ui.language;
    let s = tr(lang);
    let t = s.settings;

    let snap = draft.read().clone();
    let local = draft_local.read().clone();
    let ui_p = &snap.ui_preferences;

    let mut accent_hex_input = use_signal(|| ui_p.accent_color.clone());
    let mut accent_error = use_signal(|| false);

    let current_theme = ThemeMode::from_str_lossy(&ui_p.theme);
    let current_preset = VisualPreset::from_str_lossy(&ui_p.preset);
    let current_density = DensityMode::from_str_lossy(&ui_p.density);
    let current_accent = ui_p.accent_color.clone();
    let current_font = ui_p.font_family.clone();
    let current_font_size = ui_p.font_size.clamp(11, 18);
    let picker_hex = if current_accent.starts_with('#') && current_accent.len() == 7 {
        current_accent.clone()
    } else {
        "#15803d".to_string()
    };

    let card = "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]";
    let card_title = "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]";
    let field = "flex flex-col gap-[5px] min-w-0";
    let lbl = "text-[11.5px] font-semibold text-muted-foreground";
    let hint = "text-[11px] text-muted-foreground";
    let chk_lbl = "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer";
    let inp = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let inp_flex = "flex-1 min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let chip_idle = "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent";
    let chip_active = "h-7 px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors";
    let swatch_idle = "inline-flex items-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-border bg-background text-[11.5px]";
    let swatch_active = "inline-flex items-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-primary ring-1 ring-primary bg-background text-[11.5px] font-semibold";
    let btn_subtle = "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_subtle_sm = "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-border bg-card text-foreground text-xs font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_primary_sm = "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-primary bg-primary text-primary-foreground text-xs font-semibold whitespace-nowrap transition-colors hover:opacity-90 disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-general",
            // 1. Appearance, Theme, Presets, Accent Color, Density, Typography & Reduced Motion
            section { class: card,
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    div {
                        h3 { class: card_title,
                            IconPalette { size: 15 }
                            span { "{t.sec_appearance}" }
                        }
                        p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{t.sec_appearance_desc}" }
                    }
                }

                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_language}" }
                        select {
                            class: inp,
                            "data-testid": "sel-setting-language",
                            value: "{snap.language}",
                            onchange: move |evt| {
                                let code = evt.value();
                                draft.write().language = code.clone();
                                state.write().ui.language = Language::from_code(&code);
                            },
                            option { value: "zh-CN", selected: snap.language != "en", "简体中文 (zh-CN)" }
                            option { value: "en", selected: snap.language == "en", "English (en)" }
                        }
                    }

                    div { class: field,
                        label { class: lbl, "{t.lbl_theme}" }
                        div { class: "flex flex-wrap gap-1.5",
                            for (mode, label) in [
                                (ThemeMode::System, t.theme_system),
                                (ThemeMode::Light, t.theme_light),
                                (ThemeMode::Dark, t.theme_dark),
                            ] {
                                button {
                                    class: if current_theme == mode { chip_active } else { chip_idle },
                                    "data-testid": "btn-theme-{mode.as_str()}",
                                    onclick: move |_| {
                                        draft.write().ui_preferences.theme = mode.as_str().to_string();
                                        state.write().ui.theme = mode;
                                    },
                                    "{label}"
                                }
                            }
                        }
                    }
                }

                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_preset}" }
                        div { class: "flex flex-wrap gap-1.5",
                            for (mode, label) in [
                                (VisualPreset::Modern, s.views.preset_modern),
                                (VisualPreset::Classic, s.views.preset_classic),
                                (VisualPreset::HighContrast, s.views.preset_high_contrast),
                            ] {
                                button {
                                    class: if current_preset == mode { chip_active } else { chip_idle },
                                    "data-testid": "btn-preset-{mode.as_str()}",
                                    onclick: move |_| {
                                        draft.write().ui_preferences.preset = mode.as_str().to_string();
                                        state.write().ui.preset = mode;
                                    },
                                    "{label}"
                                }
                            }
                        }
                    }

                    div { class: field,
                        label { class: lbl, "{t.lbl_density}" }
                        div { class: "flex flex-wrap gap-1.5",
                            for (mode, label) in [
                                (DensityMode::Compact, s.views.density_compact),
                                (DensityMode::Comfortable, s.views.density_comfortable),
                                (DensityMode::Spacious, s.views.density_spacious),
                            ] {
                                button {
                                    class: if current_density == mode { chip_active } else { chip_idle },
                                    "data-testid": "btn-density-{mode.as_str()}",
                                    onclick: move |_| {
                                        draft.write().ui_preferences.density = mode.as_str().to_string();
                                        state.write().ui.density = mode;
                                    },
                                    "{label}"
                                }
                            }
                        }
                    }
                }

                // Accent Color Presets + Custom Hex Input
                div { class: field,
                    label { class: lbl, "{t.lbl_accent_color}" }
                    div { class: "flex items-center flex-wrap gap-2",
                        for &(name, hex) in ACCENT_PRESETS {
                            {
                                let active = current_accent.eq_ignore_ascii_case(hex);
                                let dot_color = if hex.is_empty() { "#15803d" } else { hex };
                                let label = if hex.is_empty() { t.accent_default } else { name };
                                rsx! {
                                    button {
                                        key: "swatch-{name}",
                                        class: if active { swatch_active } else { swatch_idle },
                                        onclick: move |_| {
                                            draft.write().ui_preferences.accent_color = hex.to_string();
                                            state.write().ui.accent_color = hex.to_string();
                                            accent_hex_input.set(hex.to_string());
                                            accent_error.set(false);
                                        },
                                        span { class: "w-3 h-3 rounded-full border border-black/20 shrink-0", style: "background: {dot_color};" }
                                        span { "{label}" }
                                    }
                                }
                            }
                        }
                        input {
                            class: "w-[34px] h-[30px] p-0.5 rounded-(--radius) border border-input bg-background cursor-pointer",
                            r#type: "color",
                            value: "{picker_hex}",
                            oninput: move |evt| {
                                let val = evt.value();
                                if let Some(norm) = normalize_hex_accent(&val) {
                                    draft.write().ui_preferences.accent_color = norm.clone();
                                    state.write().ui.accent_color = norm.clone();
                                    accent_hex_input.set(norm);
                                    accent_error.set(false);
                                }
                            },
                        }
                        input {
                            class: "min-w-0 h-7 px-[7px] rounded-(--radius) border border-input bg-background text-foreground text-xs transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 num",
                            style: "width: 112px;",
                            r#type: "text",
                            placeholder: "#15803d",
                            "data-testid": "inp-accent-hex",
                            value: "{accent_hex_input}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                accent_hex_input.set(raw.clone());
                                if let Some(norm) = normalize_hex_accent(&raw) {
                                    draft.write().ui_preferences.accent_color = norm.clone();
                                    state.write().ui.accent_color = norm;
                                    accent_error.set(false);
                                } else {
                                    accent_error.set(true);
                                }
                            },
                        }
                    }
                    span {
                        class: hint,
                        style: if *accent_error.read() { "color: var(--status-danger);" } else { "" },
                        "{t.accent_custom_hint}"
                    }
                }

                // UI Font Family & Font Size (11..18px)
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_font_family}" }
                        div { class: "flex items-center gap-1.5 w-full",
                            select {
                                class: inp_flex,
                                "data-testid": "sel-font-preset",
                                value: "{current_font}",
                                onchange: move |evt| {
                                    let val = evt.value();
                                    draft.write().ui_preferences.font_family = val.clone();
                                    state.write().ui.font_family = val;
                                },
                                for &(label, val) in FONT_PRESETS {
                                    option {
                                        value: "{val}",
                                        selected: current_font == val,
                                        {if val.is_empty() { t.font_system_default } else { label }}
                                    }
                                }
                            }
                            input {
                                class: inp_flex,
                                r#type: "text",
                                placeholder: "{t.font_system_default}",
                                "data-testid": "inp-font-family",
                                value: "{current_font}",
                                oninput: move |evt| {
                                    let val = evt.value();
                                    draft.write().ui_preferences.font_family = val.clone();
                                    state.write().ui.font_family = val;
                                },
                            }
                        }
                    }

                    div { class: field,
                        label { class: lbl, "{t.lbl_font_size}: {current_font_size}px" }
                        div { class: "flex items-center gap-1.5 w-full",
                            input {
                                style: "flex: 1;",
                                r#type: "range",
                                min: "11",
                                max: "18",
                                step: "1",
                                "data-testid": "rng-font-size",
                                value: "{current_font_size}",
                                oninput: move |evt| {
                                    if let Ok(sz) = evt.value().parse::<u16>() {
                                        let clamped = sz.clamp(11, 18);
                                        draft.write().ui_preferences.font_size = clamped;
                                        state.write().ui.font_size = clamped;
                                    }
                                },
                            }
                            span { class: "num", style: "width: 42px; text-align: right;", "{current_font_size}px" }
                        }
                    }
                }

                label { class: chk_lbl,
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-reduced-motion",
                        checked: ui_p.reduced_motion,
                        onchange: move |evt| {
                            let val = evt.checked();
                            draft.write().ui_preferences.reduced_motion = val;
                            state.write().ui.reduced_motion = val;
                        },
                    }
                    span { "{t.lbl_reduced_motion}" }
                }
            }

            // 2. Default Download Directory & Native Window / Tray Integration
            section { class: card,
                h3 { class: card_title,
                    IconFolder { size: 15 }
                    span { "{t.sec_workspace}" }
                }
                div { class: field,
                    label { class: lbl, "{t.lbl_download_dir}" }
                    div { class: "flex items-center gap-1.5 w-full",
                        input {
                            class: "{inp_flex} num",
                            r#type: "text",
                            "data-testid": "inp-default-download-dir",
                            value: "{snap.download_dir}",
                            oninput: move |evt| draft.write().download_dir = evt.value(),
                        }
                        button {
                            class: btn_subtle,
                            onclick: move |_| {
                                let cur = draft.read().download_dir.clone();
                                let initial = (!cur.trim().is_empty()).then(|| Path::new(cur.trim()));
                                if let Some(picked) = pick_directory(initial) {
                                    draft.write().download_dir = picked.display().to_string();
                                }
                            },
                            "{t.btn_browse}"
                        }
                    }
                }

                div { class: "grid grid-cols-2 gap-2.5",
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-close-to-tray",
                            checked: snap.close_to_tray,
                            onchange: move |evt| draft.write().close_to_tray = evt.checked(),
                        }
                        span { "{t.lbl_close_to_tray}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-setting-clipboard-monitor",
                            checked: snap.clipboard_monitor_enabled,
                            onchange: move |evt| draft.write().clipboard_monitor_enabled = evt.checked(),
                        }
                        span { "{t.lbl_clipboard_monitor}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-setting-drop-target",
                            checked: snap.drop_target_enabled,
                            onchange: move |evt| draft.write().drop_target_enabled = evt.checked(),
                        }
                        span { "{t.lbl_drop_target}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-setting-show-complete",
                            checked: local.show_complete_window,
                            onchange: move |evt| draft_local.write().show_complete_window = evt.checked(),
                        }
                        span { "{t.lbl_show_complete_win}" }
                    }
                    label { class: chk_lbl,
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-setting-progress-minimized",
                            checked: local.progress_start_minimized,
                            onchange: move |evt| draft_local.write().progress_start_minimized = evt.checked(),
                        }
                        span { "{t.lbl_progress_minimized}" }
                    }
                }
            }

            // 3. Quick Update Settings & Manual Check
            section { class: card,
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    h3 { class: card_title,
                        IconRefresh { size: 15 }
                        span { "{t.sec_quick_update}" }
                    }
                    span { class: "{hint} num",
                        "{t.update_current_ver}: v{CURRENT_VERSION}"
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "{field} justify-end pb-[5px]",
                        label { class: chk_lbl,
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-quick-update-enabled",
                                checked: snap.quick_update_enabled,
                                onchange: move |evt| draft.write().quick_update_enabled = evt.checked(),
                            }
                            span { "{t.lbl_quick_update_enabled}" }
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_quick_update_days}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            min: "1",
                            max: "90",
                            "data-testid": "inp-quick-update-days",
                            value: "{snap.quick_update_interval_days}",
                            oninput: move |evt| {
                                if let Ok(days) = evt.value().parse::<u32>() {
                                    draft.write().quick_update_interval_days = days.clamp(1, 90);
                                }
                            },
                        }
                    }
                }
                {
                    let (update_status, last_checked) = {
                        let st = state.read();
                        (st.update_status.clone(), st.prefs.last_update_check_unix)
                    };
                    let checking = matches!(update_status, UpdateCheckStatus::Checking);
                    let last_label = match last_checked {
                        Some(ts) if ts > 0 => format_local_timestamp(ts as i64),
                        _ => t.update_never_checked.to_string(),
                    };
                    let status_base = "inline-flex items-center gap-1.5 px-[9px] py-[5px] rounded-sm text-[11.5px] font-semibold";
                    rsx! {
                        div { class: "flex items-center justify-between gap-3 flex-wrap pt-2 border-t border-border",
                            div { class: "inline-flex items-center gap-2 flex-wrap",
                                span { class: "{hint} num",
                                    "{t.update_last_checked}: {last_label}"
                                }
                                match update_status {
                                    UpdateCheckStatus::Idle => rsx! {},
                                    UpdateCheckStatus::Checking => rsx! {
                                        span { class: status_base, "data-testid": "update-status-checking",
                                            "{t.update_checking}"
                                        }
                                    },
                                    UpdateCheckStatus::UpToDate { ref latest_version, .. } => rsx! {
                                        span { class: "{status_base} bg-accent-soft text-status-ok num", "data-testid": "update-status-uptodate",
                                            IconCheckCircle { size: 13 }
                                            span { "{t.update_up_to_date} (v{latest_version})" }
                                        }
                                    },
                                    UpdateCheckStatus::Available(ref info) => rsx! {
                                        span { class: "{status_base} bg-accent-soft text-status-ok num", "data-testid": "update-status-available",
                                            IconCheckCircle { size: 13 }
                                            span { "{t.update_available_title}: v{info.latest_version}" }
                                        }
                                    },
                                    UpdateCheckStatus::Error(ref err) => rsx! {
                                        span { class: "{status_base} bg-danger-soft text-status-danger", "data-testid": "update-status-error",
                                            "{t.update_check_failed}: {err}"
                                        }
                                    },
                                }
                            }
                            div { class: "inline-flex items-center gap-2 flex-wrap",
                                if matches!(state.read().update_status, UpdateCheckStatus::Available(_)) {
                                    button {
                                        class: btn_primary_sm,
                                        "data-testid": "btn-settings-open-update",
                                        onclick: move |_| state.write().open_dialog(ActiveDialog::UpdateAvailable),
                                        "{t.btn_view_update}"
                                    }
                                }
                                button {
                                    class: btn_subtle_sm,
                                    disabled: checking,
                                    "data-testid": "btn-check-updates-now",
                                    onclick: move |_| trigger_manual_update_check(state),
                                    IconRefresh { size: 13 }
                                    span { "{t.btn_check_updates_now}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
