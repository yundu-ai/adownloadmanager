#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use adm_desktop::app::App;
use adm_desktop::bootstrap::{
    acquire_single_instance_or_focus, ensure_daemon_auto_launched, init_portable_mode, DesktopCli,
    DesktopLaunchContext,
};
use adm_desktop::i18n::{tr, Language};
use clap::Parser;
use dioxus::desktop::{Config, LogicalSize, WindowBuilder, WindowCloseBehaviour};
use tracing::{error, info};

fn main() {
    tracing_subscriber::fmt()
        .log_internal_errors(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    // 1. Parse CLI and configure Portable Mode (`--data-dir`) before touching locks or prefs.
    let cli = DesktopCli::parse();
    init_portable_mode(&cli);

    // 2. Enforce single desktop instance; hand off FocusGui to existing window if already running.
    let _instance_lock = match acquire_single_instance_or_focus(cli.port) {
        Ok(Some(lock)) => lock,
        Ok(None) => return,
        Err(e) => {
            error!(error = %e, "failed to acquire adm-desktop single-instance lock");
            std::process::exit(1);
        }
    };

    // 3. Auto-launch sibling `adm-daemon` in background when not already reachable.
    ensure_daemon_auto_launched(cli.port);

    // 4. Prepare launch context & Dioxus 0.7 Desktop window configuration.
    let launch_ctx = DesktopLaunchContext::from_cli(&cli);
    let initial_lang = Language::from_code(&launch_ctx.initial_prefs.language);
    let s = tr(initial_lang);
    let title = format!("{} — {}", s.app_name, s.app_subtitle);

    let window = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(1240.0, 760.0))
        .with_min_inner_size(LogicalSize::new(920.0, 600.0));

    let mut desktop_cfg = Config::new()
        .with_window(window)
        .with_close_behaviour(WindowCloseBehaviour::WindowHides)
        .with_tray_icon_show_window_on_click(false);

    if launch_ctx.portable_mode {
        desktop_cfg = desktop_cfg.with_data_directory(launch_ctx.data_dir.join("webview"));
    }

    info!(
        ws_port = launch_ctx.ws_port,
        portable = launch_ctx.portable_mode,
        data_dir = %launch_ctx.data_dir.display(),
        "launching adm-desktop (Dioxus 0.7 Desktop)"
    );

    dioxus::LaunchBuilder::desktop()
        .with_cfg(desktop_cfg)
        .with_context(launch_ctx)
        .launch(App);
}
