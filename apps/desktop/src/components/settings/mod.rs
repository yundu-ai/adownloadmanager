pub mod capture_tab;
pub mod categories_tab;
pub mod connection_tab;
pub mod diagnostics_tab;
pub mod download_tab;
pub mod general_tab;
pub mod helpers;
pub mod plugins_tab;
pub mod proxy_tab;
pub mod site_logins_tab;
pub mod sounds_tab;
pub mod subtitles_tab;
pub mod tools_tab;

#[cfg(test)]
mod tests;

use adm_ipc::{AppSettings, MessageBody};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::{tr, Language};
use crate::icons::{
    IconActivity, IconDownload, IconFilm, IconFilter, IconFolder, IconGlobe, IconKey, IconNetwork,
    IconPalette, IconPuzzle, IconRotateCcw, IconSave, IconSliders, IconVolume,
};
use crate::prefs::{save_prefs, DensityMode, ThemeMode, VisualPreset};
use crate::state::{ActiveView, DesktopState, SettingsTab};

use capture_tab::CaptureTab;
use categories_tab::CategoriesTab;
use connection_tab::ConnectionTab;
use diagnostics_tab::DiagnosticsTab;
use download_tab::DownloadTab;
use general_tab::GeneralTab;
use plugins_tab::PluginsTab;
use proxy_tab::ProxyTab;
use site_logins_tab::SiteLoginsTab;
use sounds_tab::SoundsTab;
use subtitles_tab::SubtitlesTab;
use tools_tab::ExternalToolsTab;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalWindowPrefs {
    pub show_complete_window: bool,
    pub progress_start_minimized: bool,
}

fn synced_settings_snapshot(st: &DesktopState) -> AppSettings {
    let mut s = st.settings.clone();
    s.language = st.ui.language.code().to_string();
    s.ui_preferences.theme = st.ui.theme.as_str().to_string();
    s.ui_preferences.preset = st.ui.preset.as_str().to_string();
    s.ui_preferences.accent_color = st.ui.accent_color.clone();
    s.ui_preferences.density = st.ui.density.as_str().to_string();
    s.ui_preferences.font_family = st.ui.font_family.clone();
    s.ui_preferences.font_size = st.ui.font_size.clamp(11, 18);
    s.ui_preferences.reduced_motion = st.ui.reduced_motion;
    s
}

fn local_prefs_snapshot(st: &DesktopState) -> LocalWindowPrefs {
    LocalWindowPrefs {
        show_complete_window: st.prefs.show_complete_window,
        progress_start_minimized: st.prefs.progress_start_minimized,
    }
}

fn apply_ui_from_settings(st: &mut DesktopState, settings: &AppSettings, local: &LocalWindowPrefs) {
    st.ui.language = Language::from_code(&settings.language);
    st.ui.theme = ThemeMode::from_str_lossy(&settings.ui_preferences.theme);
    st.ui.preset = VisualPreset::from_str_lossy(&settings.ui_preferences.preset);
    st.ui.density = DensityMode::from_str_lossy(&settings.ui_preferences.density);
    st.ui.accent_color = settings.ui_preferences.accent_color.clone();
    st.ui.font_family = settings.ui_preferences.font_family.clone();
    st.ui.font_size = settings.ui_preferences.font_size.clamp(11, 18);
    st.ui.reduced_motion = settings.ui_preferences.reduced_motion;
    st.prefs.show_complete_window = local.show_complete_window;
    st.prefs.progress_start_minimized = local.progress_start_minimized;
}

#[component]
pub fn SettingsCenter(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let mut baseline = use_signal(|| synced_settings_snapshot(&state.read()));
    let mut draft = use_signal(|| synced_settings_snapshot(&state.read()));
    let mut baseline_local = use_signal(|| local_prefs_snapshot(&state.read()));
    let mut draft_local = use_signal(|| local_prefs_snapshot(&state.read()));

    // Keep draft synced when daemon pushes external SettingsSnapshot/SettingsUpdated while clean.
    use_effect(move || {
        let external = state.read().settings.clone();
        let was_dirty = *draft.peek() != *baseline.peek()
            || *draft_local.peek() != *baseline_local.peek();
        if !was_dirty {
            let synced = synced_settings_snapshot(&state.read());
            if synced != *baseline.peek() {
                baseline.set(synced.clone());
                draft.set(synced);
            } else {
                let _ = external;
            }
        }
    });

    let snap = state.read();
    let lang = snap.ui.language;
    let active_tab = snap.ui.active_settings_tab;
    drop(snap);

    let s = tr(lang);
    let t = s.settings;
    let is_dirty =
        *draft.read() != *baseline.read() || *draft_local.read() != *baseline_local.read();

    let ipc_save = ipc.clone();

    rsx! {
        section { class: "adm-settings-page", "data-testid": "view-settings",
            header { class: "adm-settings-header",
                div {
                    h2 { class: "adm-overview-title", "{t.title}" }
                    p { class: "adm-overview-desc", "{t.subtitle}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    "data-testid": "btn-settings-back",
                    onclick: move |_| state.write().ui.active_view = ActiveView::Tasks,
                    "{s.views.back_to_tasks}"
                }
            }

            div { class: "adm-settings-body",
                // Left Vertical Section Navigation (9 tabs)
                nav { class: "adm-settings-nav", "data-testid": "settings-nav",
                    for &tab in SettingsTab::ALL {
                        {
                            let is_active = active_tab == tab;
                            let label = nav_label(t, tab);
                            rsx! {
                                button {
                                    key: "snav-{tab.as_str()}",
                                    class: if is_active {
                                        "adm-settings-nav-btn is-active"
                                    } else {
                                        "adm-settings-nav-btn"
                                    },
                                    "data-testid": "settings-nav-{tab.as_str()}",
                                    onclick: move |_| state.write().ui.active_settings_tab = tab,
                                    {nav_icon(tab)}
                                    span { "{label}" }
                                }
                            }
                        }
                    }
                }

                // Right Scrollable Form Pane
                div { class: "adm-settings-scroll", "data-testid": "settings-content",
                    match active_tab {
                        SettingsTab::General => rsx! {
                            GeneralTab { state, draft, draft_local }
                        },
                        SettingsTab::Categories => rsx! {
                            CategoriesTab { state, draft, ipc: ipc.clone() }
                        },
                        SettingsTab::Capture => rsx! {
                            CaptureTab { state, draft, ipc: ipc.clone() }
                        },
                        SettingsTab::Plugins => rsx! {
                            PluginsTab { state, ipc: ipc.clone() }
                        },
                        SettingsTab::Subtitles => rsx! {
                            SubtitlesTab { state, draft, ipc: ipc.clone() }
                        },
                        SettingsTab::ExternalTools => rsx! {
                            ExternalToolsTab { state, draft, ipc: ipc.clone() }
                        },
                        SettingsTab::Download => rsx! {
                            DownloadTab { state, draft }
                        },
                        SettingsTab::Sounds => rsx! {
                            SoundsTab { state, draft }
                        },
                        SettingsTab::Connection => rsx! {
                            ConnectionTab { state, draft }
                        },
                        SettingsTab::Proxy => rsx! {
                            ProxyTab { state, draft, ipc: ipc.clone(), is_dirty }
                        },
                        SettingsTab::SiteLogins => rsx! {
                            SiteLoginsTab { state, draft }
                        },
                        SettingsTab::Diagnostics => rsx! {
                            DiagnosticsTab { state, draft, ipc: ipc.clone() }
                        },
                    }
                }
            }

            // Bottom Sticky Save / Reset Dirty Bar
            div {
                class: if is_dirty {
                    "adm-settings-dirty-bar is-dirty"
                } else {
                    "adm-settings-dirty-bar"
                },
                "data-testid": "settings-dirty-bar",
                div { class: "adm-settings-dirty-status",
                    span { class: "adm-dirty-dot" }
                    span { {if is_dirty { t.unsaved_changes } else { t.all_saved }} }
                }
                div { class: "adm-settings-dirty-actions",
                    button {
                        class: "adm-btn adm-btn-subtle",
                        disabled: !is_dirty,
                        "data-testid": "btn-settings-reset",
                        onclick: move |_| {
                            let base = baseline.read().clone();
                            let base_loc = baseline_local.read().clone();
                            draft.set(base.clone());
                            draft_local.set(base_loc.clone());
                            let mut st = state.write();
                            apply_ui_from_settings(&mut st, &base, &base_loc);
                        },
                        IconRotateCcw { size: 13 }
                        span { "{t.btn_reset}" }
                    }
                    button {
                        class: "adm-btn adm-btn-primary",
                        disabled: !is_dirty,
                        "data-testid": "btn-settings-save",
                        onclick: move |_| {
                            let next_settings = draft.read().clone();
                            let next_local = draft_local.read().clone();
                            let prefs = {
                                let mut st = state.write();
                                st.settings = next_settings.clone();
                                apply_ui_from_settings(&mut st, &next_settings, &next_local);
                                st.ui.transient_notice = Some(tr(st.ui.language).settings.saved_toast.to_string());
                                st.sync_prefs_from_ui()
                            };
                            save_prefs(&prefs);
                            ipc_save.send(MessageBody::UpdateSettings {
                                settings: next_settings.clone(),
                            });
                            baseline.set(next_settings);
                            baseline_local.set(next_local);
                        },
                        IconSave { size: 14 }
                        span { "{t.btn_save}" }
                    }
                }
            }
        }
    }
}

fn nav_label(t: &'static crate::i18n::SettingsStrings, tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::General => t.nav_general,
        SettingsTab::Categories => t.nav_categories,
        SettingsTab::Capture => t.nav_capture,
        SettingsTab::Plugins => t.nav_plugins,
        SettingsTab::Subtitles => t.nav_subtitles,
        SettingsTab::ExternalTools => t.nav_external_tools,
        SettingsTab::Download => t.nav_download,
        SettingsTab::Sounds => t.nav_sounds,
        SettingsTab::Connection => t.nav_connection,
        SettingsTab::Proxy => t.nav_proxy,
        SettingsTab::SiteLogins => t.nav_site_logins,
        SettingsTab::Diagnostics => t.nav_diagnostics,
    }
}

fn nav_icon(tab: SettingsTab) -> Element {
    match tab {
        SettingsTab::General => rsx! { IconPalette { size: 15 } },
        SettingsTab::Categories => rsx! { IconFolder { size: 15 } },
        SettingsTab::Capture => rsx! { IconFilter { size: 15 } },
        SettingsTab::Plugins => rsx! { IconPuzzle { size: 15 } },
        SettingsTab::Subtitles => rsx! { IconFilm { size: 15 } },
        SettingsTab::ExternalTools => rsx! { IconSliders { size: 15 } },
        SettingsTab::Download => rsx! { IconDownload { size: 15 } },
        SettingsTab::Sounds => rsx! { IconVolume { size: 15 } },
        SettingsTab::Connection => rsx! { IconNetwork { size: 15 } },
        SettingsTab::Proxy => rsx! { IconGlobe { size: 15 } },
        SettingsTab::SiteLogins => rsx! { IconKey { size: 15 } },
        SettingsTab::Diagnostics => rsx! { IconActivity { size: 15 } },
    }
}

#[cfg(test)]
mod helpers_tests;
