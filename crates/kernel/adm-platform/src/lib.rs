pub mod antivirus;
pub mod fake_os;
pub mod instance_lock;
pub mod mobile;
mod notify;
pub mod os;
pub mod paths;
pub mod process;
pub mod setup;
pub mod system;
pub mod tools;
pub mod wake_timer;

pub use antivirus::{
    detect_antivirus_presets_in_dirs, detect_antivirus_presets_real, AntivirusPreset,
};
pub use fake_os::FakeOsPlatform;
pub use instance_lock::{LockError, SingleInstanceLock};
pub use mobile::{MobileHostBridge, MobileOsKind, MobilePlatform, RecordingMobileHostBridge};
pub use notify::path_to_file_uri;
pub use os::{
    BrowserKind, FfmpegInfo, OsPlatform, PlatformAction, PlatformError, PowerAction, RealOsPlatform,
};
pub use paths::{
    daemon_lock_path, data_dir, data_dir_override, default_download_dir, exe_name, gui_lock_path,
    init_data_dir_override, ipc_token_path, is_portable_mode, local_socket_endpoint, locales_dir,
    os_default_data_dir, resolve_data_dir_with, ENV_DATA_DIR, PORTABLE_DATA_SUBDIR,
    PORTABLE_FLAG_FILE, clear_daemon_stopped_by_user, daemon_stopped_by_user,
    daemon_stopped_marker_path, mark_daemon_stopped_by_user,
};
pub use process::{spawn_sibling_daemon, spawn_sibling_gui};
pub use system::{
    civil_from_days, days_from_civil, detect_system_pac_url, local_wall_clock,
    utc_wall_clock_from_unix_secs, LocalWallClock,
};
pub use wake_timer::{
    platform_wake_timer_capability_note, unix_secs_to_win32_filetime, windows_shutdown_args,
    WakeTimerStatus,
};
pub use setup::{
    all_browsers, autostart_file_path, browser_slug, build_linux_autostart_desktop,
    build_macos_launch_agent_plist, build_native_host_manifest_json,
    current_native_host_manifest_path, native_host_manifest_path, parse_browser_kind,
    resolve_native_host_executable, windows_native_host_reg_key, TargetOs,
};
