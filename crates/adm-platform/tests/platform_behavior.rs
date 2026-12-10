use adm_platform::{
    autostart_file_path, build_linux_autostart_desktop, build_macos_launch_agent_plist,
    build_native_host_manifest_json, daemon_lock_path, data_dir, default_download_dir,
    ipc_token_path, local_socket_endpoint, native_host_manifest_path, windows_native_host_reg_key,
    BrowserKind, FakeOsPlatform, FfmpegInfo, OsPlatform, PlatformAction, PowerAction,
    SingleInstanceLock, TargetOs,
};
use std::path::PathBuf;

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
    assert!(!data_dir().as_os_str().is_empty());
    assert!(!default_download_dir().as_os_str().is_empty());
    assert!(ipc_token_path().starts_with(data_dir()));
    assert!(daemon_lock_path().starts_with(data_dir()));
    let endpoint = local_socket_endpoint();
    assert!(!endpoint.is_empty());
    #[cfg(windows)]
    assert!(endpoint.starts_with(r"\\.\pipe\"));
    #[cfg(unix)]
    assert!(endpoint.ends_with(".sock"));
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
