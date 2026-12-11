mod daemon;
mod dialogs;
mod native_ops;
mod tray;
mod windows;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{Manager, WindowEvent};

use daemon::get_daemon_connection_info;
use dialogs::{pick_folder, pick_open_file, pick_save_file};
use native_ops::{
    open_file_with_system, read_clipboard_text, read_local_link_file, start_file_drag,
    write_export_file,
};
use windows::{
    ShellState, close_child_window, focus_main_window, open_child_window, set_always_on_top,
    set_close_to_tray, set_taskbar_progress, set_window_title, show_and_focus_main,
    toggle_drop_target_window,
};

fn parse_data_dir_arg() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--data-dir" {
            return args.next().map(PathBuf::from);
        }
        if let Some(rest) = arg.strip_prefix("--data-dir=") {
            if !rest.is_empty() {
                return Some(PathBuf::from(rest));
            }
        }
    }
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Some(dir) = parse_data_dir_arg() {
        adm_platform::init_data_dir_override(Some(dir));
    }

    let mut builder = tauri::Builder::default()
        .manage(ShellState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_and_focus_main(app);
        }));
    }

    builder
        .setup(|app| {
            #[cfg(desktop)]
            tray::setup_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let close_to_tray = window
                        .app_handle()
                        .state::<ShellState>()
                        .close_to_tray
                        .load(Ordering::Relaxed);
                    if close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_daemon_connection_info,
            set_taskbar_progress,
            set_close_to_tray,
            focus_main_window,
            open_child_window,
            close_child_window,
            toggle_drop_target_window,
            set_always_on_top,
            set_window_title,
            open_file_with_system,
            read_clipboard_text,
            read_local_link_file,
            start_file_drag,
            write_export_file,
            pick_folder,
            pick_open_file,
            pick_save_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running ADM Tauri desktop application");
}
