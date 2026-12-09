use adm_platform::{
    daemon_lock_path, data_dir, default_download_dir, ipc_token_path, local_socket_endpoint,
    BrowserKind, FakeOsPlatform, FfmpegInfo, OsPlatform, PlatformAction, PowerAction,
    SingleInstanceLock,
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
