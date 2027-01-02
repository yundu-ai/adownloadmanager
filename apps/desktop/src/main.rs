#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use adm_desktop_core::bootstrap::{
    DesktopCli, DesktopLaunchContext, acquire_single_instance_or_focus,
    ensure_daemon_auto_launched, init_portable_mode,
};
use clap::Parser;
use tracing::{error, warn};

fn main() {
    tracing_subscriber::fmt()
        .log_internal_errors(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = DesktopCli::parse();
    init_portable_mode(&cli);

    let _instance_lock = match acquire_single_instance_or_focus(cli.port) {
        Ok(Some(lock)) => lock,
        Ok(None) => return,
        Err(e) => {
            error!(error = %e, "failed to acquire adm-desktop single-instance lock");
            std::process::exit(1);
        }
    };

    if let Err(error) = adm_platform::clear_daemon_stopped_by_user() {
        warn!(%error, "failed to clear daemon stop marker before launch");
    }
    ensure_daemon_auto_launched(cli.port);

    let launch_ctx = DesktopLaunchContext::from_cli(&cli);
    if let Err(err) = adm_desktop::app::run(launch_ctx) {
        eprintln!("adm-desktop: {err}");
        std::process::exit(1);
    }
}
