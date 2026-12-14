use adm_ipc::MessageBody;
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::shell::toolbar_customizer::{toolbar_item_label, ToolbarCustomizer};
use crate::format::format_speed;
use crate::i18n::tr;
use crate::icons::{
    IconBroom, IconClipboard, IconFilm, IconGauge, IconGlobe, IconMonitor, IconMoon, IconPause,
    IconPlay, IconPlus, IconSearch, IconSidebar, IconSliders, IconStack, IconStop, IconSun,
    IconTarget, IconTrash, IconX,
};
use crate::prefs::{save_prefs, TaskViewMode, ThemeMode};
use crate::state::{ActiveDialog, ActiveView, BatchIoTab, DesktopState};

#[component]
pub fn TopBar(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let mut customizer_open = use_signal(|| false);

    let snap = state.read();
    let lang = snap.ui.language;
    let theme = snap.ui.theme;
    let task_view_mode = snap.ui.task_view_mode;
    let active_view = snap.ui.active_view;
    let search_query = snap.search_query.clone();
    let total_speed = snap.total_speed_bps();
    let total_conns = snap.total_active_connections();
    let limiter_enabled = snap.settings.speed_limiter_enabled;
    let limit_kbps = snap.settings.global_speed_limit_kbps;
    let drop_target_enabled = snap.settings.drop_target_enabled;
    let pending_offers_count = snap.pending_offers.len();
    let first_offer_id = snap.pending_offers.first().map(|o| o.offer_id.clone());
    let selected_ids = snap.selected_ids.clone();
    let visible_toolbar = snap.prefs.ordered_visible_toolbar_items();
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
    let ipc_drop_target = ipc.clone();
    let ipc_theme = ipc.clone();
    let ipc_lang = ipc.clone();
    let has_selection = !selected_ids.is_empty();

    rsx! {
        header {
            class: "adm-topbar",
            "data-testid": "top-bar",
            // Left: Sidebar toggle + customizable action buttons + customizer trigger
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

                for key in visible_toolbar.into_iter() {
                    {render_toolbar_button(&key, lang, state, ipc.clone(), selected_ids.clone(), has_selection)}
                }

                div { class: "adm-popover-anchor",
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-icon",
                        title: "{s.top_bar.customize_toolbar}",
                        "data-testid": "btn-customize-toolbar",
                        onclick: move |evt| {
                            evt.stop_propagation();
                            let next = !*customizer_open.read();
                            customizer_open.set(next);
                        },
                        IconSliders { size: 14 }
                    }
                    if *customizer_open.read() {
                        ToolbarCustomizer { state, open: customizer_open }
                    }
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
                                evt.stop_propagation();
                                state.write().search_query.clear();
                            } else {
                                evt.stop_propagation();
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

            // Right: View Switcher + Speed & Limiter/Quota Capsule + Theme Cycle + 中文 / EN Switcher
            div { class: "adm-topbar-right",
                if active_view == ActiveView::Tasks {
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        "data-testid": "btn-toggle-task-view",
                        title: if lang == crate::i18n::Language::ZhCn {
                            "切换官网工作台视图 / 13 列多列表格视图"
                        } else {
                            "Toggle Workbench / 13-Column Table View"
                        },
                        onclick: move |_| {
                            let prefs = {
                                let mut st = state.write();
                                st.ui.task_view_mode = st.ui.task_view_mode.toggle();
                                st.sync_prefs_from_ui()
                            };
                            save_prefs(&prefs);
                        },
                        match (task_view_mode, lang) {
                            (TaskViewMode::Workbench, crate::i18n::Language::ZhCn) => "表格视图",
                            (TaskViewMode::Workbench, crate::i18n::Language::En) => "Table",
                            (TaskViewMode::Table, crate::i18n::Language::ZhCn) => "工作台",
                            (TaskViewMode::Table, crate::i18n::Language::En) => "Workbench",
                        }
                    }
                }
                if pending_offers_count > 0 {
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs adm-pill-info num",
                        "data-testid": "btn-pending-offers-pill",
                        onclick: move |_| {
                            if let Some(ref oid) = first_offer_id {
                                state.write().ui.pending_offer_window_id = Some(oid.clone());
                            }
                        },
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
                    span { class: "adm-capsule-speed num", "{total_conns} conn · {format_speed(total_speed)}" }
                    span { class: "adm-capsule-tag", "{limiter_tag}" }
                    if quota_paused_count > 0 {
                        span { class: "adm-pill-warn", "{s.top_bar.quota_pill_active}" }
                    }
                }
                button {
                    class: if drop_target_enabled {
                        "adm-btn adm-btn-subtle adm-btn-icon adm-pin-btn is-pinned"
                    } else {
                        "adm-btn adm-btn-subtle adm-btn-icon"
                    },
                    title: "{s.windows.toggle_drop_target}",
                    "data-testid": "btn-toggle-drop-target",
                    onclick: move |_| {
                        let next_settings = {
                            let mut st = state.write();
                            st.settings.drop_target_enabled = !st.settings.drop_target_enabled;
                            st.settings.clone()
                        };
                        ipc_drop_target.send(MessageBody::UpdateSettings {
                            settings: next_settings,
                        });
                    },
                    IconTarget { size: 15 }
                }
                button {
                    class: "adm-btn adm-btn-subtle adm-btn-icon",
                    title: "{theme_title}",
                    "data-testid": "btn-theme-cycle",
                    onclick: move |_| {
                        let (prefs, next_settings) = {
                            let mut st = state.write();
                            let next_theme = st.ui.theme.cycle();
                            st.ui.theme = next_theme;
                            st.settings.ui_preferences.theme = next_theme.as_str().to_string();
                            let prefs = st.sync_prefs_from_ui();
                            (prefs, st.settings.clone())
                        };
                        save_prefs(&prefs);
                        ipc_theme.send(MessageBody::UpdateSettings {
                            settings: next_settings,
                        });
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

fn render_toolbar_button(
    key: &str,
    lang: crate::i18n::Language,
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    selected_ids: Vec<String>,
    has_selection: bool,
) -> Element {
    let label = toolbar_item_label(lang, key);
    match key {
        "add_url" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-primary",
                "data-testid": "btn-new-download",
                onclick: move |_| {
                    let mut st = state.write();
                    st.ui.active_view = ActiveView::Tasks;
                    st.open_dialog(ActiveDialog::AddDownload { initial_url: None });
                },
                IconPlus { size: 15 }
                span { "{label}" }
            }
        },
        "add_media" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle",
                "data-testid": "btn-new-stream",
                onclick: move |_| {
                    let mut st = state.write();
                    st.ui.active_view = ActiveView::Tasks;
                    st.open_dialog(ActiveDialog::AddMedia { initial_url: None });
                },
                IconFilm { size: 15 }
                span { "{label}" }
            }
        },
        "batch_pattern" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle",
                "data-testid": "btn-batch-io",
                onclick: move |_| {
                    let mut st = state.write();
                    st.ui.active_view = ActiveView::Tasks;
                    st.open_dialog(ActiveDialog::BatchIo {
                        initial_tab: BatchIoTab::Pattern,
                    });
                },
                IconStack { size: 14 }
                span { "{label}" }
            }
        },
        "batch_clipboard" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle",
                "data-testid": "btn-batch-clipboard",
                onclick: move |_| {
                    let mut st = state.write();
                    st.ui.active_view = ActiveView::Tasks;
                    st.open_dialog(ActiveDialog::ClipboardImport);
                },
                IconClipboard { size: 14 }
                span { "{label}" }
            }
        },
        "grabber" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle",
                "data-testid": "btn-site-grabber",
                onclick: move |_| {
                    state.write().ui.active_view = ActiveView::Grabber;
                },
                IconGlobe { size: 15 }
                span { "{label}" }
            }
        },
        "resume" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle",
                title: "{label}",
                disabled: !has_selection,
                "data-testid": "btn-tb-resume",
                onclick: move |_| {
                    for tid in selected_ids.iter() {
                        ipc.send(MessageBody::ResumeTask { task_id: tid.clone() });
                    }
                    ipc.send(MessageBody::ListTasks);
                },
                IconPlay { size: 13 }
                span { "{label}" }
            }
        },
        "pause" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle",
                title: "{label}",
                disabled: !has_selection,
                "data-testid": "btn-tb-pause",
                onclick: move |_| {
                    for tid in selected_ids.iter() {
                        ipc.send(MessageBody::CancelTask { task_id: tid.clone() });
                    }
                    ipc.send(MessageBody::ListTasks);
                },
                IconPause { size: 13 }
                span { "{label}" }
            }
        },
        "stop_all" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle",
                title: "{label}",
                "data-testid": "btn-tb-stop-all",
                onclick: move |_| {
                    ipc.send_and_refresh_tasks(MessageBody::PauseAllTasks);
                },
                IconStop { size: 13 }
                span { "{label}" }
            }
        },
        "clear_completed" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle",
                title: "{label}",
                "data-testid": "btn-tb-clear-completed",
                onclick: move |_| {
                    ipc.send_and_refresh_tasks(MessageBody::ClearCompletedTasks {
                        delete_files: false,
                    });
                },
                IconBroom { size: 14 }
                span { "{label}" }
            }
        },
        "delete_selected" => rsx! {
            button {
                key: "tb-{key}",
                class: "adm-btn adm-btn-subtle adm-btn-danger-ghost",
                title: "{label}",
                disabled: !has_selection,
                "data-testid": "btn-tb-delete-selected",
                onclick: move |_| {
                    if !selected_ids.is_empty() {
                        state.write().open_dialog(ActiveDialog::DeleteTasks {
                            task_ids: selected_ids.clone(),
                        });
                    }
                },
                IconTrash { size: 14 }
                span { "{label}" }
            }
        },
        _ => rsx! {},
    }
}
