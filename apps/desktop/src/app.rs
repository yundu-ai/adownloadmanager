//! Desktop runtime wiring `WinitHost` (multi-window, close-to-tray, resize hook, system theme
//! sync, bitmap texture sync) to `AdmWsClient`, system tray, clipboard monitor, sound player,
//! and auto-update checks.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use adm_desktop_core::bootstrap::DesktopLaunchContext;
use adm_desktop_core::clipboard_monitor::run_clipboard_monitor_loop;
use adm_desktop_core::ipc_client::{AdmWsClient, WsClientConfig, WsEvent};
use adm_desktop_core::prefs::save_prefs;
use adm_desktop_core::sound_player::dispatch_outcome_sounds;
use adm_desktop_core::state::DesktopState;
use adm_desktop_core::tray::TrayAction;
use adm_desktop_core::updater::{
    CURRENT_VERSION, UpdateCheckOutcome, UpdateCheckStatus, check_for_updates, now_unix_secs,
    should_auto_check,
};
use adm_desktop_core::window_types::{WindowHostCommand, WindowKey, format_window_title};
use adm_ipc::MessageBody;
use ironside_core::geometry::Size;
use ironside_platform::{TaskbarProgressState, WindowConfig, WindowController};
use ironside_reactivity::Signal;
use ironside_engine::bitmap::BitmapTextureRegistry;
use crate::host::{CloseAction, DesktopEventProxy, HostExtensionHooks, WinitHost};
use tokio::sync::watch;
use tracing::{info, warn};

use crate::context::{AppCtx, ArboardClipboard, HostActions};
use crate::ipc::IpcHandle;
use crate::theme::apply_adm_theme;
use crate::tray::{IronsideTray, handle_tray_action};
use crate::ui::shell::ShellRoot;
use crate::windows::WindowManager;

/// Custom events delivered onto the Ironside UI thread.
#[derive(Debug)]
pub enum AppEvent {
    Ws(Box<WsEvent>),
    TrayMenuId(String),
    Tray(TrayAction),
    OpenChildWindow(WindowKey),
    CloseChildWindow(WindowKey),
    DragChildWindow(WindowKey),
    WindowCommand(WindowHostCommand),
    RemoteBitmapLoaded {
        url: String,
        bytes: Option<Vec<u8>>,
    },
    UpdateCheckFinished {
        result: Result<UpdateCheckOutcome, String>,
        manual: bool,
    },
    TriggerUpdateCheck,
    Quit,
}

type Shared<T> = Arc<Mutex<Option<T>>>;

fn get_shared<T: Clone>(slot: &Shared<T>) -> Option<T> {
    slot.lock().ok().and_then(|g| g.clone())
}

pub fn run(launch_ctx: DesktopLaunchContext) -> Result<(), String> {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("tokio runtime: {e}"))?,
    );

    let initial_state =
        DesktopState::from_prefs(launch_ctx.initial_prefs.clone(), launch_ctx.portable_mode);
    apply_adm_theme(
        initial_state.ui.theme,
        initial_state.ui.preset,
        &initial_state.ui.accent_color,
    );

    let (state_watch_tx, state_watch_rx) = watch::channel(initial_state.clone());
    let state_watch_tx = Arc::new(state_watch_tx);
    let state_watch_rx_slot = Arc::new(Mutex::new(Some(state_watch_rx)));

    let ws_cfg = WsClientConfig {
        port: launch_ctx.ws_port,
        ..WsClientConfig::default()
    };
    let (ws_client, ws_rx) = {
        let _guard = rt.enter();
        AdmWsClient::start(ws_cfg)
    };
    let ipc = IpcHandle::live(ws_client);
    let ws_rx_slot = Arc::new(Mutex::new(Some(ws_rx)));

    let proxy_slot: Shared<DesktopEventProxy<AppEvent>> = Arc::new(Mutex::new(None));
    let clipboard = Arc::new(ArboardClipboard::new());
    let bitmaps = BitmapTextureRegistry::new();
    let state_sig = Signal::new(initial_state.clone());
    let viewport_sig = Signal::new(Size::new(1240.0, 760.0));

    let p_open = proxy_slot.clone();
    let p_close = proxy_slot.clone();
    let p_drag = proxy_slot.clone();
    let p_cmd = proxy_slot.clone();
    let p_bmp = proxy_slot.clone();
    let p_upd = proxy_slot.clone();
    let p_quit = proxy_slot.clone();
    let rt_bmp = Arc::clone(&rt);

    let host_actions = Rc::new(HostActions::desktop(
        Rc::new(move |key| {
            if let Some(p) = get_shared(&p_open) {
                let _ = p.send_custom(AppEvent::OpenChildWindow(key));
            }
        }),
        Rc::new(move |key| {
            if let Some(p) = get_shared(&p_close) {
                let _ = p.send_custom(AppEvent::CloseChildWindow(key));
            }
        }),
        Rc::new(move |key| {
            if let Some(p) = get_shared(&p_drag) {
                let _ = p.send_custom(AppEvent::DragChildWindow(key));
            }
        }),
        Rc::new(move |cmd| {
            if let Some(p) = get_shared(&p_cmd) {
                let _ = p.send_custom(AppEvent::WindowCommand(cmd));
            }
        }),
        Rc::new(move |url| {
            let Some(p) = get_shared(&p_bmp) else {
                return;
            };
            rt_bmp.spawn(async move {
                let bytes = fetch_image_bytes(&url).await;
                let _ = p.send_custom(AppEvent::RemoteBitmapLoaded { url, bytes });
            });
        }),
        Rc::new(move || {
            if let Some(p) = get_shared(&p_upd) {
                let _ = p.send_custom(AppEvent::TriggerUpdateCheck);
            }
        }),
        Rc::new(move || {
            if let Some(p) = get_shared(&p_quit) {
                let _ = p.send_custom(AppEvent::Quit);
            }
        }),
    ));

    let ctx = AppCtx::new(
        state_sig,
        ipc.clone(),
        clipboard,
        bitmaps.clone(),
        viewport_sig.clone(),
        host_actions,
    );

    let tray_slot: Rc<RefCell<Option<Rc<RefCell<IronsideTray>>>>> = Rc::default();
    let window_mgr: Rc<RefCell<WindowManager>> = Rc::new(RefCell::new(WindowManager::new()));
    let auto_update_checked = Rc::new(RefCell::new(false));

    let tray_ready = Rc::clone(&tray_slot);
    let tray_events = Rc::clone(&tray_slot);
    let tray_close = Rc::clone(&tray_slot);
    let mgr_events = Rc::clone(&window_mgr);
    let mgr_closed = Rc::clone(&window_mgr);
    let ctx_events = ctx.clone();
    let ctx_close = ctx.clone();
    let rt_ready = Arc::clone(&rt);
    let rt_events = Arc::clone(&rt);
    let ipc_ready = ipc.clone();
    let proxy_ready = proxy_slot.clone();
    let proxy_events = proxy_slot.clone();
    let watch_tx_events = Arc::clone(&state_watch_tx);
    let initial_lang = initial_state.ui.language;
    let primary_handle_slot: Rc<RefCell<Option<ironside_platform::WindowHandle>>> = Rc::default();
    let primary_for_resize = Rc::clone(&primary_handle_slot);
    let primary_for_close = Rc::clone(&primary_handle_slot);

    let hooks = HostExtensionHooks {
        on_window_ready: Some(Box::new(move |_controller, event_proxy| {
            if let Ok(mut slot) = proxy_ready.lock() {
                *slot = Some(event_proxy.clone());
            }
            *tray_ready.borrow_mut() = IronsideTray::try_install(initial_lang, event_proxy.clone());

            if let Ok(mut guard) = ws_rx_slot.lock()
                && let Some(mut rx) = guard.take()
            {
                let p = event_proxy.clone();
                rt_ready.spawn(async move {
                    while let Some(ev) = rx.recv().await {
                        if p.send_custom(AppEvent::Ws(Box::new(ev))).is_err() {
                            break;
                        }
                    }
                });
            }

            if let Ok(mut guard) = state_watch_rx_slot.lock()
                && let Some(state_rx) = guard.take()
            {
                let ipc_clip = ipc_ready.clone();
                rt_ready.spawn(async move {
                    run_clipboard_monitor_loop(state_rx, move |msg| ipc_clip.send(msg)).await;
                });
            }
        })),
        on_multi_window_event: Some(Box::new(move |event, host| {
            if primary_handle_slot.borrow().is_none() {
                *primary_handle_slot.borrow_mut() = host.primary_handle();
            }
            match event {
                AppEvent::Ws(ev) => match *ev {
                    WsEvent::StatusChanged(status) => {
                        let snap = ctx_events.update_state(|st| {
                            st.set_connection_status(status);
                            st.clone()
                        });
                        let _ = watch_tx_events.send(snap);
                    }
                    WsEvent::Message(msg) => {
                        ctx_events.apply_async_response(&msg);
                        let is_settings_snap = matches!(msg, MessageBody::SettingsSnapshot { .. });
                        let is_settings_msg =
                            is_settings_snap || matches!(msg, MessageBody::SettingsUpdated { .. });
                        let (outcome, snap) = ctx_events.update_state(|st| {
                            let out = st.apply_message(msg);
                            (out, st.clone())
                        });
                        if is_settings_msg {
                            save_prefs(&snap.prefs);
                            ctx_events.sync_theme_from_state();
                        }
                        let _ = watch_tx_events.send(snap.clone());

                        if is_settings_snap && !*auto_update_checked.borrow() {
                            *auto_update_checked.borrow_mut() = true;
                            if should_auto_check(
                                snap.settings.quick_update_enabled,
                                snap.settings.quick_update_interval_days,
                                snap.prefs.last_update_check_unix,
                                now_unix_secs(),
                            ) && let Some(p) = get_shared(&proxy_events)
                            {
                                spawn_update_check(&rt_events, p, false);
                            }
                        }
                        if outcome.needs_task_list_refresh {
                            ctx_events.ipc.send(MessageBody::ListTasks);
                        }
                        dispatch_outcome_sounds(&snap.settings.sound_events, &outcome);
                        mgr_events
                            .borrow_mut()
                            .apply_outcome(&ctx_events, host, &snap, &outcome);
                        mgr_events.borrow_mut().sync_drop_target(
                            &ctx_events,
                            host,
                            snap.settings.drop_target_enabled,
                        );
                        if let Some(pending_tid) = ctx_events
                            .update_state(|st| st.ui.pending_progress_window_task_id.take())
                        {
                            mgr_events.borrow_mut().open_or_focus(
                                &ctx_events,
                                host,
                                WindowKey::Progress(pending_tid),
                                snap.prefs.progress_start_minimized,
                            );
                        }
                        if let Some(pending_oid) =
                            ctx_events.update_state(|st| st.ui.pending_offer_window_id.take())
                        {
                            mgr_events.borrow_mut().open_or_focus(
                                &ctx_events,
                                host,
                                WindowKey::Offer(pending_oid),
                                false,
                            );
                        }

                        if let Some(primary) = host.primary_handle() {
                            let title = format_window_title(
                                snap.ui.language,
                                snap.aggregate_active_progress(),
                                snap.total_speed_bps(),
                                snap.sidebar_counts().active,
                            );
                            let _ = host.set_window_title(primary, &title);
                            if let Some(ctrl) = host.controller(primary) {
                                let progress = match snap.aggregate_active_progress() {
                                    Some(r) => TaskbarProgressState::Normal(r as f32),
                                    None if snap.sidebar_counts().active > 0 => {
                                        TaskbarProgressState::Indeterminate
                                    }
                                    None => TaskbarProgressState::None,
                                };
                                let _ = ctrl.set_taskbar_progress(progress);
                            }
                            if outcome.focus_window {
                                let _ = host.show_window(primary);
                                let _ = host.focus_window(primary);
                            }
                        }
                        if let Some(tray) = tray_events.borrow().as_ref() {
                            tray.borrow_mut().update_status(
                                snap.ui.language,
                                snap.total_speed_bps(),
                                snap.settings.speed_limiter_enabled,
                            );
                        }
                        if outcome.exit_app {
                            mgr_events.borrow_mut().close_all(host);
                            ctx_events.ipc.shutdown();
                            host.exit();
                        }
                    }
                },
                AppEvent::TrayMenuId(raw_id) => {
                    let act = tray_events
                        .borrow()
                        .as_ref()
                        .and_then(|t| t.borrow().action_for_id_str(&raw_id));
                    if let Some(action) = act {
                        handle_tray_action(action, &ctx_events, host, &mut mgr_events.borrow_mut());
                    }
                }
                AppEvent::Tray(action) => {
                    handle_tray_action(action, &ctx_events, host, &mut mgr_events.borrow_mut());
                }
                AppEvent::OpenChildWindow(key) => {
                    let start_min = matches!(key, WindowKey::Progress(_))
                        && ctx_events.state.get().prefs.progress_start_minimized;
                    mgr_events
                        .borrow_mut()
                        .open_or_focus(&ctx_events, host, key, start_min);
                }
                AppEvent::CloseChildWindow(key) => {
                    mgr_events.borrow_mut().close(host, &key);
                }
                AppEvent::DragChildWindow(key) => {
                    mgr_events.borrow().drag(host, &key);
                }
                AppEvent::WindowCommand(cmd) => {
                    mgr_events
                        .borrow_mut()
                        .dispatch_host_command(&ctx_events, host, cmd);
                }
                AppEvent::RemoteBitmapLoaded { url, bytes } => {
                    ctx_events.finish_remote_bitmap(url, bytes);
                }
                AppEvent::TriggerUpdateCheck => {
                    ctx_events.update_state(|st| {
                        st.update_status = UpdateCheckStatus::Checking;
                    });
                    if let Some(p) = get_shared(&proxy_events) {
                        spawn_update_check(&rt_events, p, true);
                    }
                }
                AppEvent::UpdateCheckFinished { result, manual } => {
                    ctx_events.update_state(|st| match result {
                        Ok(outcome) => {
                            let prefs = st.record_update_outcome(outcome, manual);
                            save_prefs(&prefs);
                        }
                        Err(err) => {
                            if manual {
                                st.update_status = UpdateCheckStatus::Error(err);
                            }
                        }
                    });
                }
                AppEvent::Quit => {
                    let handles = mgr_events.borrow_mut().take_all_handles();
                    for handle in handles {
                        let _ = host.close_window(handle);
                    }
                    ctx_events.ipc.shutdown();
                    host.exit();
                }
            }
        })),
        on_window_close_requested: Some(Box::new(move |handle, _controller| {
            let is_primary = primary_for_close
                .borrow()
                .map_or(handle == ironside_platform::WindowHandle(1), |p| {
                    p == handle
                });
            if is_primary {
                let close_to_tray = ctx_close.state.get().settings.close_to_tray;
                let has_tray = tray_close.borrow().is_some();
                if close_to_tray && has_tray {
                    return CloseAction::Hide;
                }
            }
            CloseAction::Close
        })),
        on_window_closed: Some(Box::new(move |handle| {
            // `close()` / `close_all()` remove handles before calling `host.close_window()`,
            // which invokes this hook synchronously on the same thread.
            if let Ok(mut mgr) = mgr_closed.try_borrow_mut() {
                mgr.on_window_closed(handle);
            }
        })),
        on_window_resized: Some(Box::new(move |handle, logical, _scale| {
            let is_primary = primary_for_resize
                .borrow()
                .map_or(handle == ironside_platform::WindowHandle(1), |p| {
                    p == handle
                });
            if is_primary && logical.width > 0.0 && logical.height > 0.0 {
                viewport_sig.set(logical);
            }
        })),
        bitmap_registry: Some(bitmaps),
        ..HostExtensionHooks::default()
    };

    let s = ctx.strings();
    let title = format!("{} — {}", s.app_name, s.app_subtitle);
    let config = WindowConfig::new(title, 1240, 760).with_min_size(920, 600);

    info!(
        ws_port = launch_ctx.ws_port,
        portable = launch_ctx.portable_mode,
        "launching adm-desktop"
    );

    let result = WinitHost::run_with_extensions(config, ShellRoot::new(ctx), hooks)
        .map_err(|e| format!("Ironside host: {e}"));
    drop(tray_slot);
    ipc.shutdown();
    if let Err(ref e) = result {
        warn!(error = %e, "adm-desktop exited with error");
    }
    result
}

fn spawn_update_check(
    rt: &tokio::runtime::Runtime,
    proxy: DesktopEventProxy<AppEvent>,
    manual: bool,
) {
    rt.spawn(async move {
        let result = check_for_updates(None, CURRENT_VERSION).await;
        let _ = proxy.send_custom(AppEvent::UpdateCheckFinished { result, manual });
    });
}

async fn fetch_image_bytes(url: &str) -> Option<Vec<u8>> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .ok()?;
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    Some(bytes.to_vec())
}
