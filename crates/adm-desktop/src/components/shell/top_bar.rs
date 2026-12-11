use adm_ipc::MessageBody;
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::format::format_speed;
use crate::i18n::tr;
use crate::icons::{
    IconFilm, IconGauge, IconGlobe, IconMonitor, IconMoon, IconPlus, IconSearch, IconSidebar,
    IconStack, IconSun, IconX,
};
use crate::prefs::{save_prefs, ThemeMode};
use crate::state::{ActiveView, DesktopState};

#[component]
pub fn TopBar(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let theme = snap.ui.theme;
    let search_query = snap.search_query.clone();
    let total_speed = snap.total_speed_bps();
    let limiter_enabled = snap.settings.speed_limiter_enabled;
    let limit_kbps = snap.settings.global_speed_limit_kbps;
    let pending_offers_count = snap.pending_offers.len();
    let quota_paused_count = snap
        .quota
        .as_ref()
        .map(|q| q.quota_paused_task_ids.len())
        .unwrap_or(0);
    drop(snap);

    let s = tr(lang);
    let theme_title = match theme {
        ThemeMode::System => s.top_bar.theme_system,
        ThemeMode::Light => s.top_bar.theme_light,
        ThemeMode::Dark => s.top_bar.theme_dark,
    };
    let limiter_tag = if limiter_enabled {
        if limit_kbps > 0 {
            format!("{} ({limit_kbps} KB/s)", s.top_bar.limiter_on)
        } else {
            s.top_bar.limiter_on.to_string()
        }
    } else {
        s.top_bar.limiter_off.to_string()
    };

    let ipc_limiter = ipc.clone();
    let ipc_lang = ipc.clone();

    rsx! {
        header {
            class: "adm-topbar",
            "data-testid": "top-bar",
            // Left: Sidebar toggle + primary New Download + Stream/Batch/Grabber quick actions
            div { class: "adm-topbar-left",
                button {
                    class: "adm-btn adm-btn-icon",
                    title: "{s.top_bar.toggle_sidebar}",
                    "data-testid": "btn-toggle-sidebar",
                    onclick: move |_| {
                        let prefs = {
                            let mut st = state.write();
                            st.ui.sidebar_collapsed = !st.ui.sidebar_collapsed;
                            st.sync_prefs_from_ui()
                        };
                        save_prefs(&prefs);
                    },
                    IconSidebar {}
                }
                button {
                    class: "adm-btn adm-btn-primary",
                    "data-testid": "btn-new-download",
                    onclick: move |_| {
                        let mut st = state.write();
                        st.ui.active_view = ActiveView::Tasks;
                        st.ui.transient_notice = Some(s.top_bar.new_download.to_string());
                    },
                    IconPlus { size: 15 }
                    span { "{s.top_bar.new_download}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    "data-testid": "btn-new-stream",
                    onclick: move |_| {
                        let mut st = state.write();
                        st.ui.active_view = ActiveView::Tasks;
                        st.ui.transient_notice = Some(s.top_bar.new_stream.to_string());
                    },
                    IconFilm { size: 15 }
                    span { "{s.top_bar.new_stream}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    "data-testid": "btn-batch-io",
                    onclick: move |_| {
                        let mut st = state.write();
                        st.ui.active_view = ActiveView::Tasks;
                        st.ui.transient_notice = Some(s.top_bar.batch_io.to_string());
                    },
                    IconStack { size: 15 }
                    span { "{s.top_bar.batch_io}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    "data-testid": "btn-site-grabber",
                    onclick: move |_| {
                        state.write().ui.active_view = ActiveView::Grabber;
                    },
                    IconGlobe { size: 15 }
                    span { "{s.top_bar.site_grabber}" }
                }
            }

            // Center: Global Search Input (Ctrl/Cmd+F focus, Escape clear)
            div { class: "adm-topbar-center",
                div { class: "adm-search",
                    span { class: "adm-search-icon", IconSearch { size: 14 } }
                    input {
                        id: "adm-global-search",
                        class: "adm-search-input",
                        r#type: "text",
                        placeholder: "{s.top_bar.search_placeholder}",
                        value: "{search_query}",
                        oninput: move |evt| {
                            state.write().search_query = evt.value();
                        },
                        onkeydown: move |evt| {
                            if evt.key() == Key::Escape {
                                state.write().search_query.clear();
                            }
                        },
                    }
                    if !search_query.is_empty() {
                        button {
                            class: "adm-search-clear",
                            title: "{s.top_bar.clear_search}",
                            onclick: move |_| {
                                state.write().search_query.clear();
                            },
                            IconX { size: 13 }
                        }
                    }
                }
            }

            // Right: Speed & Limiter/Quota Capsule + Theme Cycle + 中文 / EN Switcher
            div { class: "adm-topbar-right",
                if pending_offers_count > 0 {
                    span { class: "adm-pill-info num",
                        "{s.top_bar.pending_offers_prefix}: {pending_offers_count}"
                    }
                }
                button {
                    class: if limiter_enabled { "adm-capsule is-limited" } else { "adm-capsule" },
                    "data-testid": "speed-limiter-capsule",
                    onclick: move |_| {
                        let (next_enabled, kbps) = {
                            let mut st = state.write();
                            st.settings.speed_limiter_enabled = !st.settings.speed_limiter_enabled;
                            (st.settings.speed_limiter_enabled, st.settings.global_speed_limit_kbps)
                        };
                        ipc_limiter.send(MessageBody::SetGlobalSpeedLimiter {
                            enabled: next_enabled,
                            limit_kbps: kbps,
                        });
                    },
                    IconGauge { size: 15 }
                    span { class: "adm-capsule-speed num", "{format_speed(total_speed)}" }
                    span { class: "adm-capsule-tag", "{limiter_tag}" }
                    if quota_paused_count > 0 {
                        span { class: "adm-pill-warn", "{s.top_bar.quota_pill_active}" }
                    }
                }
                button {
                    class: "adm-btn adm-btn-subtle adm-btn-icon",
                    title: "{theme_title}",
                    "data-testid": "btn-theme-cycle",
                    onclick: move |_| {
                        let prefs = {
                            let mut st = state.write();
                            st.ui.theme = st.ui.theme.cycle();
                            st.sync_prefs_from_ui()
                        };
                        save_prefs(&prefs);
                    },
                    match theme {
                        ThemeMode::System => rsx! { IconMonitor { size: 15 } },
                        ThemeMode::Light => rsx! { IconSun { size: 15 } },
                        ThemeMode::Dark => rsx! { IconMoon { size: 15 } },
                    }
                }
                button {
                    class: "adm-btn adm-btn-subtle",
                    title: "{s.top_bar.switch_language}",
                    "data-testid": "btn-lang-toggle",
                    onclick: move |_| {
                        let (prefs, next_settings) = {
                            let mut st = state.write();
                            let next_lang = st.ui.language.toggle();
                            st.ui.language = next_lang;
                            st.settings.language = next_lang.code().to_string();
                            let prefs = st.sync_prefs_from_ui();
                            (prefs, st.settings.clone())
                        };
                        save_prefs(&prefs);
                        ipc_lang.send(MessageBody::UpdateSettings {
                            settings: next_settings,
                        });
                    },
                    span { "{lang.short_label()}" }
                }
            }
        }
    }
}
