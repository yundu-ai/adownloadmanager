#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;

use adm_ipc::MessageBody;
use dioxus::desktop::{
    use_tray_icon_event_handler, use_tray_menu_event_handler, DesktopContext, WindowCloseBehaviour,
};
use dioxus::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::bootstrap::DesktopLaunchContext;
use crate::components::dialogs::DialogHost;
use crate::components::shell::ShellFrame;
use crate::ipc_client::{AdmWsClient, WsClientConfig, WsEvent};
use crate::prefs::ThemeMode;
use crate::state::{ActiveDialog, ActiveView, DesktopState};
use crate::tray::{DesktopTray, TrayAction};
use crate::window_ops::{
    format_window_title, show_and_focus_window, sync_native_window, toggle_window_visibility,
};

pub const THEME_CSS: &str = include_str!("../assets/theme.css");
pub const LAYOUT_CSS: &str = include_str!("../assets/layout.css");
pub const VIEWS_CSS: &str = include_str!("../assets/views.css");
pub const TASKS_CSS: &str = include_str!("../assets/tasks.css");
pub const INSPECTOR_CSS: &str = include_str!("../assets/inspector.css");
pub const DIALOGS_CSS: &str = include_str!("../assets/dialogs.css");

/// Lightweight cloneable IPC dispatcher injected into shell components (no-op in SSR tests).
#[derive(Clone, Default)]
pub struct IpcHandle {
    inner: Option<Arc<AdmWsClient>>,
}

impl PartialEq for IpcHandle {
    fn eq(&self, other: &Self) -> bool {
        match (&self.inner, &other.inner) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl IpcHandle {
    pub fn noop() -> Self {
        Self { inner: None }
    }

    pub fn live(client: AdmWsClient) -> Self {
        Self {
            inner: Some(Arc::new(client)),
        }
    }

    pub fn send(&self, body: MessageBody) {
        if let Some(ref client) = self.inner {
            client.send(body);
        }
    }

    pub fn send_and_refresh_tasks(&self, body: MessageBody) {
        if let Some(ref client) = self.inner {
            client.send(body);
            client.send(MessageBody::ListTasks);
        }
    }

    pub async fn request(&self, body: MessageBody) -> Result<MessageBody, String> {
        match &self.inner {
            Some(client) => client.request(body).await,
            None => Err("IPC client unavailable".to_string()),
        }
    }

    pub fn shutdown(&self) {
        if let Some(ref client) = self.inner {
            client.shutdown();
        }
    }
}

/// Deterministic root shell component usable both in Desktop WebView and `dioxus-ssr` tests.
#[component]
pub fn ShellRoot(state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let theme = snap.ui.theme;
    let preset = snap.ui.preset;
    let density = snap.ui.density;
    let reduced_motion = snap.ui.reduced_motion;
    let lang = snap.ui.language;
    let accent = snap.ui.accent_color.trim().to_string();
    drop(snap);

    let shell_class = if theme == ThemeMode::Dark {
        "adm-shell dark"
    } else {
        "adm-shell"
    };
    let shell_style = if accent.is_empty() {
        String::new()
    } else {
        format!("--accent-brand: {accent};")
    };

    rsx! {
        style { dangerous_inner_html: "{THEME_CSS}" }
        style { dangerous_inner_html: "{LAYOUT_CSS}" }
        style { dangerous_inner_html: "{VIEWS_CSS}" }
        style { dangerous_inner_html: "{TASKS_CSS}" }
        style { dangerous_inner_html: "{INSPECTOR_CSS}" }
        style { dangerous_inner_html: "{DIALOGS_CSS}" }
        div {
            class: "{shell_class}",
            style: "{shell_style}",
            tabindex: "0",
            "data-testid": "adm-shell",
            "data-theme": "{theme.as_str()}",
            "data-preset": "{preset.as_str()}",
            "data-density": "{density.as_str()}",
            "data-reduced-motion": if reduced_motion { "true" } else { "false" },
            "data-lang": "{lang.code()}",
            onkeydown: move |evt| {
                let mods = evt.modifiers();
                let key = evt.key();
                let is_find = (mods.ctrl() || mods.meta())
                    && matches!(key, Key::Character(ref ch) if ch.eq_ignore_ascii_case("f"));
                let is_select_all = (mods.ctrl() || mods.meta())
                    && matches!(key, Key::Character(ref ch) if ch.eq_ignore_ascii_case("a"));

                let (has_dialog, has_dup, in_tasks) = {
                    let st = state.read();
                    (
                        st.ui.active_dialog.is_some(),
                        !st.pending_duplicates.is_empty(),
                        st.ui.active_view == ActiveView::Tasks,
                    )
                };

                if is_find && !has_dialog && !has_dup {
                    evt.prevent_default();
                    let _ = dioxus::document::eval(
                        "const el = document.getElementById('adm-global-search'); if (el) { el.focus(); el.select(); }",
                    );
                } else if is_select_all && in_tasks && !has_dialog && !has_dup {
                    evt.prevent_default();
                    state.write().select_all_visible();
                } else if key == Key::Delete && in_tasks && !has_dialog && !has_dup {
                    let ids = state.read().selected_ids.clone();
                    if !ids.is_empty() {
                        evt.prevent_default();
                        state.write().open_dialog(ActiveDialog::DeleteTasks { task_ids: ids });
                    }
                } else if key == Key::Escape {
                    let mut st = state.write();
                    if st.ui.active_dialog.is_some() {
                        st.close_dialog();
                    } else if st.active_inspector_id.is_some() {
                        st.active_inspector_id = None;
                    } else if !st.search_query.is_empty() {
                        st.search_query.clear();
                    }
                }
            },
            ShellFrame { state, ipc: ipc.clone() }
            DialogHost { state, ipc }
        }
    }
}

/// Live Dioxus 0.7 Desktop root component wiring WebSocket IPC, system tray, and native window sync.
#[component]
pub fn App() -> Element {
    let launch_ctx = use_hook(|| {
        try_consume_context::<DesktopLaunchContext>().unwrap_or(DesktopLaunchContext {
            ws_port: adm_ipc::DEFAULT_WS_PORT,
            portable_mode: adm_platform::is_portable_mode(),
            data_dir: adm_platform::data_dir(),
            initial_prefs: crate::prefs::DesktopUiPrefs::default(),
        })
    });

    let state = use_signal(|| {
        DesktopState::from_prefs(launch_ctx.initial_prefs.clone(), launch_ctx.portable_mode)
    });

    let desktop_opt = use_hook(try_consume_context::<DesktopContext>);
    let ws_port = launch_ctx.ws_port;

    // Start resilient WebSocket client once and retain event receiver for coroutine.
    let ws_init = use_hook(|| {
        let mut cfg = WsClientConfig::default();
        cfg.port = ws_port;
        let (client, rx) = AdmWsClient::start(cfg);
        (IpcHandle::live(client), Rc::new(RefCell::new(Some(rx))))
    });
    let ipc = ws_init.0.clone();
    let rx_slot = ws_init.1.clone();

    // Shutdown WS cleanly when root component drops.
    let ipc_drop = ipc.clone();
    use_drop(move || {
        ipc_drop.shutdown();
    });

    // Feed incoming WebSocket events into reactive DesktopState.
    let ipc_corr = ipc.clone();
    let desktop_corr = desktop_opt.clone();
    use_hook(|| {
        let maybe_rx: Option<mpsc::UnboundedReceiver<WsEvent>> = rx_slot.borrow_mut().take();
        if let Some(mut rx) = maybe_rx {
            let mut st_sig = state;
            spawn(async move {
                while let Some(ev) = rx.recv().await {
                    match ev {
                        WsEvent::StatusChanged(status) => {
                            st_sig.write().set_connection_status(status);
                        }
                        WsEvent::Message(msg) => {
                            let outcome = st_sig.write().apply_message(msg);
                            if outcome.needs_task_list_refresh {
                                ipc_corr.send(MessageBody::ListTasks);
                            }
                            if outcome.focus_window {
                                if let Some(ref desktop) = desktop_corr {
                                    show_and_focus_window(desktop);
                                }
                            }
                            if outcome.exit_app {
                                if let Some(ref desktop) = desktop_corr {
                                    desktop.set_close_behavior(WindowCloseBehaviour::WindowCloses);
                                    desktop.close();
                                }
                            }
                        }
                    }
                }
            });
        }
    });

    // Native desktop tray + window title/progress/close-to-tray bridge (skipped under SSR).
    if desktop_opt.is_some() {
        return rsx! {
            DesktopNativeBridge { state, ipc: ipc.clone() }
            ShellRoot { state, ipc }
        };
    }

    rsx! {
        ShellRoot { state, ipc }
    }
}

#[component]
fn DesktopNativeBridge(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let desktop = dioxus::desktop::use_window();
    let initial_lang = state.peek().ui.language;
    let tray_cell: Rc<RefCell<Option<DesktopTray>>> =
        use_hook(|| Rc::new(RefCell::new(DesktopTray::try_create(initial_lang))));

    // Handle tray context menu actions via Dioxus Desktop event bridge.
    let tray_for_menu = tray_cell.clone();
    let desktop_for_menu = desktop.clone();
    let ipc_for_menu = ipc.clone();
    use_tray_menu_event_handler(move |ev| {
        let action = tray_for_menu
            .borrow()
            .as_ref()
            .and_then(|tray| tray.action_for_menu_id(ev.id()));
        if let Some(act) = action {
            dispatch_tray_action(act, &mut state, &ipc_for_menu, &desktop_for_menu);
        }
    });

    // Handle left-click on tray icon to toggle main window visibility.
    let desktop_for_icon = desktop.clone();
    let ipc_for_icon = ipc.clone();
    use_tray_icon_event_handler(move |ev| {
        if let Some(act) = DesktopTray::action_for_tray_event(ev) {
            dispatch_tray_action(act, &mut state, &ipc_for_icon, &desktop_for_icon);
        }
    });

    // Keep native window title badge, taskbar progress, close-to-tray, and tray tooltip synced.
    let tray_for_sync = tray_cell.clone();
    let desktop_for_sync = desktop.clone();
    use_effect(move || {
        let snap = state.read();
        let lang = snap.ui.language;
        let total_speed = snap.total_speed_bps();
        let active_count = snap.sidebar_counts().active;
        let active_progress = snap.aggregate_active_progress();
        let close_to_tray = snap.settings.close_to_tray;
        let limiter_enabled = snap.settings.speed_limiter_enabled;
        let has_quota_paused = snap
            .quota
            .as_ref()
            .is_some_and(|q| q.has_paused_tasks());
        drop(snap);

        let tray_available = {
            let mut guard = tray_for_sync.borrow_mut();
            if let Some(ref mut tray) = *guard {
                tray.update_status(lang, total_speed, limiter_enabled);
                true
            } else {
                false
            }
        };

        let title = format_window_title(lang, active_progress, total_speed, active_count);
        sync_native_window(
            &desktop_for_sync,
            &title,
            close_to_tray,
            tray_available,
            active_count,
            active_progress,
            has_quota_paused,
        );
    });

    rsx! {}
}

fn dispatch_tray_action(
    action: TrayAction,
    state: &mut Signal<DesktopState>,
    ipc: &IpcHandle,
    desktop: &DesktopContext,
) {
    match action {
        TrayAction::ToggleMainWindow => {
            toggle_window_visibility(desktop);
        }
        TrayAction::NewDownload => {
            show_and_focus_window(desktop);
            let mut st = state.write();
            st.ui.active_view = ActiveView::Tasks;
            st.open_dialog(crate::state::ActiveDialog::AddDownload { initial_url: None });
        }
        TrayAction::ToggleSpeedLimiter => {
            let (next_enabled, limit_kbps) = {
                let mut st = state.write();
                st.settings.speed_limiter_enabled = !st.settings.speed_limiter_enabled;
                (
                    st.settings.speed_limiter_enabled,
                    st.settings.global_speed_limit_kbps,
                )
            };
            ipc.send(MessageBody::SetGlobalSpeedLimiter {
                enabled: next_enabled,
                limit_kbps,
            });
        }
        TrayAction::ToggleClipboardMonitor => {
            let next_settings = {
                let mut st = state.write();
                st.settings.clipboard_monitor_enabled = !st.settings.clipboard_monitor_enabled;
                st.settings.clone()
            };
            ipc.send(MessageBody::UpdateSettings {
                settings: next_settings,
            });
        }
        TrayAction::ToggleDropTarget => {
            let next_settings = {
                let mut st = state.write();
                st.settings.drop_target_enabled = !st.settings.drop_target_enabled;
                st.settings.clone()
            };
            ipc.send(MessageBody::UpdateSettings {
                settings: next_settings,
            });
        }
        TrayAction::StopAll => {
            ipc.send(MessageBody::PauseAllTasks);
        }
        TrayAction::Quit => {
            ipc.shutdown();
            desktop.set_close_behavior(WindowCloseBehaviour::WindowCloses);
            desktop.close();
        }
    }
}
