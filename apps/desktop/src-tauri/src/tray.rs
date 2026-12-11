use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter};

use crate::windows::{show_and_focus_main, toggle_main_visibility};

pub const TRAY_ACTION_EVENT: &str = "adm://tray-action";

#[derive(Debug, Clone, Serialize)]
pub struct TrayActionPayload {
    pub action: String,
}

fn emit_tray_action(app: &AppHandle, action: &str) {
    let _ = app.emit(
        TRAY_ACTION_EVENT,
        TrayActionPayload {
            action: action.to_string(),
        },
    );
}

pub fn setup_tray(app: &App) -> tauri::Result<()> {
    let toggle_main = MenuItem::with_id(app, "toggle_main", "Show / Hide ADM", true, None::<&str>)?;
    let new_download = MenuItem::with_id(app, "new_download", "New Download", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let toggle_limiter = MenuItem::with_id(
        app,
        "toggle_speed_limiter",
        "Toggle Speed Limiter",
        true,
        None::<&str>,
    )?;
    let toggle_clipboard = MenuItem::with_id(
        app,
        "toggle_clipboard",
        "Toggle Clipboard Monitor",
        true,
        None::<&str>,
    )?;
    let toggle_drop_target = MenuItem::with_id(
        app,
        "toggle_drop_target",
        "Toggle Drop Target",
        true,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let stop_all = MenuItem::with_id(app, "stop_all", "Stop All Downloads", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit ADM", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle_main,
            &new_download,
            &sep1,
            &toggle_limiter,
            &toggle_clipboard,
            &toggle_drop_target,
            &sep2,
            &stop_all,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("adm-tray")
        .menu(&menu)
        .tooltip("ADM Download Manager")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle_main" => toggle_main_visibility(app),
            "new_download" => {
                show_and_focus_main(app);
                emit_tray_action(app, "new_download");
            }
            "toggle_speed_limiter" => emit_tray_action(app, "toggle_speed_limiter"),
            "toggle_clipboard" => emit_tray_action(app, "toggle_clipboard"),
            "toggle_drop_target" => emit_tray_action(app, "toggle_drop_target"),
            "stop_all" => emit_tray_action(app, "stop_all"),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_and_focus_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
