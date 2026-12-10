use adm_platform::{
    autostart_file_path, build_linux_autostart_desktop, build_macos_launch_agent_plist,
    build_native_host_manifest_json, daemon_lock_path, data_dir, days_from_civil,
    default_download_dir, gui_lock_path, init_data_dir_override, ipc_token_path, is_portable_mode,
    local_socket_endpoint, locales_dir, native_host_manifest_path, os_default_data_dir,
    platform_wake_timer_capability_note, resolve_data_dir_with, unix_secs_to_win32_filetime,
    utc_wall_clock_from_unix_secs, windows_native_host_reg_key, windows_shutdown_args,
    BrowserKind, FakeOsPlatform, FfmpegInfo, OsPlatform, PlatformAction, PowerAction,
    RealOsPlatform, SingleInstanceLock, TargetOs, WakeTimerStatus, PORTABLE_DATA_SUBDIR,
    PORTABLE_FLAG_FILE,
};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Mutex;

static PATH_ENV_LOCK: Mutex<()> = Mutex::new(());

struct OverrideResetGuard;
impl Drop for OverrideResetGuard {
    fn drop(&mut self) {
        init_data_dir_override(None);
    }
}

#[test]
fn single_instance_lock_blocks_second_acquirer_until_dropped() {
    let dir = std::env::temp_dir().join(format!(
        "adm_lock_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let lock_path = dir.join("adm-daemon.lock");

    let first = SingleInstanceLock::try_acquire(&lock_path)
        .expect("first lock acquire should succeed")
        .expect("first lock should be granted");

    let second = SingleInstanceLock::try_acquire(&lock_path)
        .expect("second lock probe should not error");
    assert!(
        second.is_none(),
        "second instance must not acquire lock while first holds it"
    );

    drop(first);

    let third = SingleInstanceLock::try_acquire(&lock_path)
        .expect("third lock acquire should succeed")
        .expect("lock must be re-acquirable after first instance drops");
    drop(third);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fake_os_platform_records_all_actions_without_side_effects() {
    let fake = FakeOsPlatform::new();
    let sample_file = PathBuf::from("/tmp/sample.zip");
    let exe = PathBuf::from("/usr/local/bin/adm-daemon");
    let manifest = PathBuf::from("/tmp/com.adm.downloader.json");

    fake.open_file(&sample_file).unwrap();
    fake.reveal_in_folder(&sample_file).unwrap();
    fake.notify("Download Complete", "sample.zip").unwrap();
    fake.set_autostart(true, &exe).unwrap();
    fake.install_native_host(BrowserKind::Firefox, &manifest).unwrap();
    fake.uninstall_native_host(BrowserKind::Chrome).unwrap();
    fake.power_action(PowerAction::Sleep).unwrap();

    assert!(fake.detect_ffmpeg(None).is_none());
    fake.set_ffmpeg(Some(FfmpegInfo {
        path: PathBuf::from("/usr/bin/ffmpeg"),
        version: "7.0".into(),
    }));
    assert_eq!(
        fake.detect_ffmpeg(None).unwrap().version,
        "7.0"
    );

    assert_eq!(
        fake.actions(),
        vec![
            PlatformAction::OpenFile(sample_file.clone()),
            PlatformAction::RevealInFolder(sample_file),
            PlatformAction::Notify {
                title: "Download Complete".into(),
                body: "sample.zip".into(),
            },
            PlatformAction::SetAutostart {
                enabled: true,
                executable: exe,
            },
            PlatformAction::InstallNativeHost {
                browser: BrowserKind::Firefox,
                manifest_path: manifest,
            },
            PlatformAction::UninstallNativeHost {
                browser: BrowserKind::Chrome,
            },
            PlatformAction::Power(PowerAction::Sleep),
        ]
    );
}

#[test]
fn cross_platform_paths_are_non_empty_and_consistent() {
    let _guard = PATH_ENV_LOCK.lock().unwrap();
    init_data_dir_override(None);
    assert!(!data_dir().as_os_str().is_empty());
    assert!(!default_download_dir().as_os_str().is_empty());
    assert!(ipc_token_path().starts_with(data_dir()));
    assert!(daemon_lock_path().starts_with(data_dir()));
    assert!(gui_lock_path().starts_with(data_dir()));
    assert!(locales_dir().starts_with(data_dir()));
    let endpoint = local_socket_endpoint();
    assert!(!endpoint.is_empty());
    #[cfg(windows)]
    assert!(endpoint.starts_with(r"\\.\pipe\"));
    #[cfg(unix)]
    assert!(endpoint.ends_with(".sock"));
}

#[test]
fn portable_mode_resolution_honors_override_env_and_portable_flag_precedence() {
    let tmp = std::env::temp_dir().join(format!(
        "adm_portable_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let fake_exe = tmp.join("adm-daemon");
    let explicit = tmp.join("cli_data");
    let env_dir = tmp.join("env_data");

    // 1. No override, no env, no portable.flag -> OS default (non-portable).
    let (resolved, portable) = resolve_data_dir_with(None, None, Some(&fake_exe));
    assert!(!portable);
    assert_eq!(resolved, os_default_data_dir());

    // 2. With portable.flag next to executable -> <exe_dir>/data (portable).
    std::fs::write(tmp.join(PORTABLE_FLAG_FILE), b"").unwrap();
    let (resolved, portable) = resolve_data_dir_with(None, None, Some(&fake_exe));
    assert!(portable);
    assert_eq!(resolved, tmp.join(PORTABLE_DATA_SUBDIR));

    // 3. ADM_DATA_DIR env var takes precedence over portable.flag.
    let (resolved, portable) = resolve_data_dir_with(None, Some(env_dir.as_os_str()), Some(&fake_exe));
    assert!(portable);
    assert_eq!(resolved, env_dir);

    // 4. Explicit override (--data-dir) takes highest precedence over ADM_DATA_DIR and portable.flag.
    let (resolved, portable) = resolve_data_dir_with(
        Some(&explicit),
        Some(env_dir.as_os_str()),
        Some(&fake_exe),
    );
    assert!(portable);
    assert_eq!(resolved, explicit);

    // 5. Empty override/env strings are ignored cleanly.
    let (resolved, portable) = resolve_data_dir_with(
        Some(PathBuf::new().as_path()),
        Some(OsStr::new("")),
        Some(&fake_exe),
    );
    assert!(portable);
    assert_eq!(resolved, tmp.join(PORTABLE_DATA_SUBDIR));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn portable_override_routes_token_locks_locales_and_socket_under_data_dir() {
    let _lock = PATH_ENV_LOCK.lock().unwrap();
    let _reset = OverrideResetGuard;

    let custom_dir = std::env::temp_dir().join(format!(
        "adm_portable_override_{}",
        std::process::id()
    ));
    init_data_dir_override(Some(custom_dir.clone()));

    assert!(is_portable_mode());
    assert_eq!(data_dir(), custom_dir);
    assert_eq!(ipc_token_path(), custom_dir.join("ipc_token"));
    assert_eq!(daemon_lock_path(), custom_dir.join("adm-daemon.lock"));
    assert_eq!(gui_lock_path(), custom_dir.join("adm-gui.lock"));
    assert_eq!(locales_dir(), custom_dir.join("locales"));

    let endpoint = local_socket_endpoint();
    #[cfg(unix)]
    assert_eq!(
        endpoint,
        custom_dir.join("adm-ipc-v1.sock").display().to_string()
    );
    #[cfg(windows)]
    assert!(endpoint.starts_with(r"\\.\pipe\adm-ipc-v1-"));
}

#[test]
fn native_host_paths_manifests_and_autostart_cover_windows_macos_linux() {
    let home = PathBuf::from("/home/tester");
    let local_app = PathBuf::from("/appdata/local");
    let host_exe = PathBuf::from("/opt/adm/adm-native-host");

    // Windows paths & HKCU registry keys
    let win_chrome = native_host_manifest_path(TargetOs::Windows, BrowserKind::Chrome, &home, &local_app);
    assert!(win_chrome.ends_with("ADM/native-messaging/chrome/com.adm.downloader.json"));
    assert_eq!(
        windows_native_host_reg_key(BrowserKind::Chrome),
        r"HKCU\Software\Google\Chrome\NativeMessagingHosts\com.adm.downloader"
    );
    assert_eq!(
        windows_native_host_reg_key(BrowserKind::Edge),
        r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\com.adm.downloader"
    );
    assert_eq!(
        windows_native_host_reg_key(BrowserKind::Brave),
        r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.adm.downloader"
    );
    assert_eq!(
        windows_native_host_reg_key(BrowserKind::Firefox),
        r"HKCU\Software\Mozilla\NativeMessagingHosts\com.adm.downloader"
    );

    // macOS Application Support manifest paths
    assert!(
        native_host_manifest_path(TargetOs::MacOs, BrowserKind::Chrome, &home, &local_app)
            .ends_with("Library/Application Support/Google/Chrome/NativeMessagingHosts/com.adm.downloader.json")
    );
    assert!(
        native_host_manifest_path(TargetOs::MacOs, BrowserKind::Firefox, &home, &local_app)
            .ends_with("Library/Application Support/Mozilla/NativeMessagingHosts/com.adm.downloader.json")
    );

    // Linux ~/.config and ~/.mozilla manifest paths
    assert!(
        native_host_manifest_path(TargetOs::Linux, BrowserKind::Brave, &home, &local_app)
            .ends_with(".config/BraveSoftware/Brave-Browser/NativeMessagingHosts/com.adm.downloader.json")
    );
    assert!(
        native_host_manifest_path(TargetOs::Linux, BrowserKind::Firefox, &home, &local_app)
            .ends_with(".mozilla/native-messaging-hosts/com.adm.downloader.json")
    );

    // Chromium vs Firefox manifest JSON schemas
    let chrome_json: serde_json::Value = serde_json::from_str(&build_native_host_manifest_json(
        BrowserKind::Chrome,
        &host_exe,
        Some("abcdefghijklmnopabcdefghijklmnop"),
    ))
    .unwrap();
    assert_eq!(chrome_json["name"], "com.adm.downloader");
    assert_eq!(chrome_json["type"], "stdio");
    assert_eq!(
        chrome_json["allowed_origins"][0],
        "chrome-extension://abcdefghijklmnopabcdefghijklmnop/"
    );

    let ff_json: serde_json::Value = serde_json::from_str(&build_native_host_manifest_json(
        BrowserKind::Firefox,
        &host_exe,
        None,
    ))
    .unwrap();
    assert_eq!(ff_json["allowed_extensions"][0], "adm@adownloadmanager.local");
    assert!(ff_json.get("allowed_origins").is_none());

    // Autostart paths & contents across OSes
    assert!(autostart_file_path(TargetOs::Windows, &home).is_none());
    assert!(autostart_file_path(TargetOs::MacOs, &home)
        .unwrap()
        .ends_with("Library/LaunchAgents/com.adm.daemon.plist"));
    assert!(autostart_file_path(TargetOs::Linux, &home)
        .unwrap()
        .ends_with(".config/autostart/adm-daemon.desktop"));

    let plist = build_macos_launch_agent_plist(&PathBuf::from("/opt/adm/adm-daemon"));
    assert!(plist.contains("com.adm.daemon"));
    assert!(plist.contains("<string>serve</string>"));
    let desktop = build_linux_autostart_desktop(&PathBuf::from("/opt/adm/adm-daemon"));
    assert!(desktop.contains("Exec=\"/opt/adm/adm-daemon\" serve"));
}

#[test]
fn force_shutdown_and_wake_timer_contract_on_fake_and_real_platform() {
    let fake = FakeOsPlatform::new();

    fake.power_action_with_options(PowerAction::Shutdown, false)
        .unwrap();
    fake.power_action_with_options(PowerAction::Shutdown, true)
        .unwrap();
    fake.power_action_with_options(PowerAction::Sleep, false)
        .unwrap();

    assert_eq!(
        fake.recorded_power_actions(),
        vec![
            (PowerAction::Shutdown, false),
            (PowerAction::Shutdown, true),
            (PowerAction::Sleep, false),
        ]
    );
    assert_eq!(windows_shutdown_args(false), &["/s", "/t", "0"]);
    assert_eq!(windows_shutdown_args(true), &["/s", "/f", "/t", "0"]);

    let wake_ts = 1_800_000_000i64;
    let status = fake.schedule_wake_timer(wake_ts).unwrap();
    assert_eq!(
        status,
        WakeTimerStatus::Scheduled {
            wake_at_unix_secs: wake_ts
        }
    );
    assert_eq!(fake.scheduled_wake_timers(), vec![wake_ts]);
    assert!(fake
        .actions()
        .contains(&PlatformAction::ScheduleWakeTimer {
            wake_at_unix_secs: wake_ts
        }));

    fake.cancel_wake_timer().unwrap();
    assert_eq!(fake.wake_timer_cancellations(), 1);
    assert!(fake.actions().contains(&PlatformAction::CancelWakeTimer));

    // Real platform capability note is non-empty and non-fatal on macOS/Linux.
    let note = platform_wake_timer_capability_note();
    assert!(!note.trim().is_empty());
    assert_eq!(RealOsPlatform.wake_timer_capability_note(), note);

    #[cfg(not(target_os = "windows"))]
    {
        let future = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            + 3600;
        let real_status = RealOsPlatform
            .schedule_wake_timer(future)
            .expect("macOS/Linux wake timer must be non-fatal");
        match real_status {
            WakeTimerStatus::RequiresPrivilege { note } => {
                assert!(
                    note.contains("pmset") || note.contains("rtcwake"),
                    "capability note should explain OS wake utility: {note}"
                );
            }
            other => panic!("expected RequiresPrivilege on Unix, got {other:?}"),
        }
        RealOsPlatform.cancel_wake_timer().unwrap();
    }

    // Verify Windows FILETIME conversion for 1970-01-01T00:00:00Z -> 11644473600 * 10^7.
    assert_eq!(
        unix_secs_to_win32_filetime(0),
        Some(116_444_736_000_000_000i64)
    );
    assert_eq!(
        unix_secs_to_win32_filetime(1),
        Some(116_444_736_010_000_000i64)
    );
}

#[test]
fn utc_wall_clock_computes_accurate_civil_dates_and_weekdays() {
    // 2026-12-25 14:30:00 UTC is a Friday (weekday = 4, Mon=0).
    let days = days_from_civil(2026, 12, 25);
    let epoch = days * 86_400 + 14 * 3600 + 30 * 60;
    let clk = utc_wall_clock_from_unix_secs(epoch);
    assert_eq!((clk.year, clk.month, clk.day), (2026, 12, 25));
    assert_eq!(clk.weekday, 4);
    assert_eq!((clk.hour, clk.minute), (14, 30));
    assert_eq!(clk.minute_epoch, epoch / 60);

    // Leap day 2024-02-29 00:05:00 UTC (Thursday, weekday = 3).
    let leap_days = days_from_civil(2024, 2, 29);
    let leap_epoch = leap_days * 86_400 + 5 * 60;
    let leap = utc_wall_clock_from_unix_secs(leap_epoch);
    assert_eq!((leap.year, leap.month, leap.day), (2024, 2, 29));
    assert_eq!(leap.weekday, 3);
    assert_eq!((leap.hour, leap.minute), (0, 5));
}
