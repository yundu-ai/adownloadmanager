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

    let nav_btn_idle = "flex items-center gap-[9px] w-full min-h-[34px] px-2.5 py-1.5 border border-transparent rounded-(--radius) bg-transparent text-sidebar-foreground text-[12.5px] font-medium text-left transition-colors hover:bg-sidebar-accent";
    let nav_btn_active = "flex items-center gap-[9px] w-full min-h-[34px] px-2.5 py-1.5 border border-primary/40 rounded-(--radius) bg-accent-soft text-primary text-[12.5px] font-semibold text-left transition-colors";
    let btn_subtle = "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_primary = "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:opacity-90 disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        section { class: "flex-1 min-h-0 flex flex-col overflow-hidden px-5 pt-4 pb-0 gap-3", "data-testid": "view-settings",
            header { class: "shrink-0 flex items-start justify-between gap-3.5",
                div {
                    h2 { class: "m-0 mb-1 text-[18px] font-semibold", "{t.title}" }
                    p { class: "m-0 text-muted-foreground text-[12.5px]", "{t.subtitle}" }
                }
                button {
                    class: btn_subtle,
                    "data-testid": "btn-settings-back",
                    onclick: move |_| state.write().ui.active_view = ActiveView::Tasks,
                    "{s.views.back_to_tasks}"
                }
            }

            div { class: "flex-1 min-h-0 grid grid-cols-[184px_minmax(0,1fr)] gap-2.5 lg:grid-cols-[222px_minmax(0,1fr)] lg:gap-3.5 overflow-hidden",
                // Left Vertical Section Navigation (9 tabs)
                nav { class: "min-h-0 overflow-y-auto p-2 rounded-lg border border-border bg-sidebar flex flex-col gap-[3px]", "data-testid": "settings-nav",
                    for &tab in SettingsTab::ALL {
                        {
                            let is_active = active_tab == tab;
                            let label = nav_label(t, tab);
                            rsx! {
                                button {
                                    key: "snav-{tab.as_str()}",
                                    class: if is_active { nav_btn_active } else { nav_btn_idle },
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
                div { class: "min-h-0 min-w-0 overflow-y-auto pt-0.5 pr-1 pb-[18px] pl-0", "data-testid": "settings-content",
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
                    "shrink-0 -mx-5 px-5 py-2.5 border-t border-primary/45 bg-accent-soft flex items-center justify-between gap-3 flex-wrap"
                } else {
                    "shrink-0 -mx-5 px-5 py-2.5 border-t border-border bg-sidebar flex items-center justify-between gap-3 flex-wrap"
                },
                "data-testid": "settings-dirty-bar",
                div {
                    class: if is_dirty {
                        "inline-flex items-center gap-2 text-xs text-foreground font-semibold"
                    } else {
                        "inline-flex items-center gap-2 text-xs text-muted-foreground"
                    },
                    span {
                        class: if is_dirty {
                            "w-2 h-2 rounded-full bg-status-warn"
                        } else {
                            "w-2 h-2 rounded-full bg-status-ok"
                        },
                    }
                    span { {if is_dirty { t.unsaved_changes } else { t.all_saved }} }
                }
                div { class: "flex items-center gap-2",
                    button {
                        class: btn_subtle,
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
                        class: btn_primary,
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
