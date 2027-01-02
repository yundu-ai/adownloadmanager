use super::updater::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_mock_release_server(status_line: &'static str, body: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });
    format!("http://{addr}/repos/yundu-ai/adownloadmanager/releases/latest")
}

#[test]
fn semver_comparison_handles_prefixes_prereleases_and_malformed_inputs() {
    // Standard comparisons & leading 'v' / 'V'
    assert!(is_newer_version("0.1.0", "v0.2.0"));
    assert!(is_newer_version("v0.1.0", "0.1.1"));
    assert!(is_newer_version("0.9.9", "V1.0.0"));
    assert!(is_newer_version("0.1.9", "0.1.10"));

    // Equal or older returns false
    assert!(!is_newer_version("0.2.0", "v0.2.0"));
    assert!(!is_newer_version("1.0.0", "0.9.9"));
    assert!(!is_newer_version("0.2.1", "0.2.0"));

    // Prerelease ordering per SemVer 2.0.0
    assert!(is_newer_version("0.2.0-beta.1", "0.2.0"));
    assert!(!is_newer_version("0.2.0", "0.2.0-rc.1"));
    assert!(is_newer_version("0.2.0-alpha.1", "0.2.0-beta.1"));
    assert!(is_newer_version("0.2.0-rc.2", "0.2.0-rc.10"));
    assert!(!is_newer_version("0.2.0-rc.10", "0.2.0-rc.2"));
    assert!(!is_newer_version("0.2.0+build.1", "0.2.0+build.2"));

    // Malformed strings fail closed safely
    assert!(!is_newer_version("0.1.0", ""));
    assert!(!is_newer_version("0.1.0", "nightly-latest"));
    assert!(!is_newer_version("invalid", "1.0.0"));
    assert!(!is_newer_version("0.1.0", "v1.2"));
}

#[test]
fn platform_asset_selection_prefers_native_installers_and_skips_checksums() {
    let assets = vec![
        ReleaseAsset {
            name: "SHA256SUMS.txt".into(),
            browser_download_url: "https://example.com/SHA256SUMS.txt".into(),
            size: 512,
            content_type: "text/plain".into(),
        },
        ReleaseAsset {
            name: "ADM-1.2.0-windows-x64-setup.exe.sha256".into(),
            browser_download_url: "https://example.com/setup.exe.sha256".into(),
            size: 96,
            content_type: "text/plain".into(),
        },
        ReleaseAsset {
            name: "ADM-1.2.0-windows-x64.msi".into(),
            browser_download_url: "https://example.com/win.msi".into(),
            size: 12_000_000,
            content_type: "application/x-msi".into(),
        },
        ReleaseAsset {
            name: "ADM-1.2.0-windows-x64-setup.exe".into(),
            browser_download_url: "https://example.com/setup.exe".into(),
            size: 10_000_000,
            content_type: "application/octet-stream".into(),
        },
        ReleaseAsset {
            name: "ADM-1.2.0-macos-arm64.dmg".into(),
            browser_download_url: "https://example.com/macos-arm64.dmg".into(),
            size: 14_000_000,
            content_type: "application/x-apple-diskimage".into(),
        },
        ReleaseAsset {
            name: "ADM-1.2.0-linux-amd64.deb".into(),
            browser_download_url: "https://example.com/linux.deb".into(),
            size: 11_000_000,
            content_type: "application/vnd.debian.binary-package".into(),
        },
        ReleaseAsset {
            name: "ADM-1.2.0-linux-x86_64.AppImage".into(),
            browser_download_url: "https://example.com/linux.AppImage".into(),
            size: 13_000_000,
            content_type: "application/octet-stream".into(),
        },
    ];

    let win = select_platform_asset(&assets, TargetPlatform::Windows).unwrap();
    assert_eq!(win.name, "ADM-1.2.0-windows-x64-setup.exe");

    let mac = select_platform_asset(&assets, TargetPlatform::MacOs).unwrap();
    assert_eq!(mac.name, "ADM-1.2.0-macos-arm64.dmg");

    let linux = select_platform_asset(&assets, TargetPlatform::Linux).unwrap();
    assert_eq!(linux.name, "ADM-1.2.0-linux-x86_64.AppImage");

    // Fallback to .deb when no AppImage exists, and .msi when no .exe exists
    let fallback_assets = vec![assets[0].clone(), assets[2].clone(), assets[5].clone()];
    assert_eq!(
        select_platform_asset(&fallback_assets, TargetPlatform::Windows)
            .unwrap()
            .name,
        "ADM-1.2.0-windows-x64.msi"
    );
    assert_eq!(
        select_platform_asset(&fallback_assets, TargetPlatform::Linux)
            .unwrap()
            .name,
        "ADM-1.2.0-linux-amd64.deb"
    );
    assert!(select_platform_asset(&fallback_assets, TargetPlatform::MacOs).is_none());
}

#[test]
fn weekly_interval_gating_respects_enabled_flag_and_elapsed_days() {
    let day = 86_400u64;
    let now = 1_750_000_000u64;

    // Disabled always skips
    assert!(!should_auto_check(false, 7, None, now));
    assert!(!should_auto_check(false, 1, Some(0), now));

    // Enabled with no prior check triggers immediately
    assert!(should_auto_check(true, 7, None, now));
    assert!(should_auto_check(true, 7, Some(0), now));

    // Checked 6 days ago -> do not check yet on a 7-day interval
    assert!(!should_auto_check(true, 7, Some(now - 6 * day), now));
    // Checked 7 days ago -> due now
    assert!(should_auto_check(true, 7, Some(now - 7 * day), now));
    // Checked 10 days ago -> due now
    assert!(should_auto_check(true, 7, Some(now - 10 * day), now));
    // Clock skew (last check in future) -> do not check
    assert!(!should_auto_check(true, 7, Some(now + 3600), now));
    // Zero interval safely clamps to 1 day
    assert!(!should_auto_check(true, 0, Some(now - 3600), now));
    assert!(should_auto_check(true, 0, Some(now - day), now));
}

#[tokio::test]
async fn quick_updater_detects_newer_release_parses_notes_and_handles_errors() {
    let payload = serde_json::json!({
        "tag_name": "v1.4.2",
        "name": "ADM v1.4.2 Stable",
        "body": "## Highlights\n- Faster segmented downloads\n- Preserves SQLite DB & settings",
        "html_url": "https://github.com/adownloadmanager/adownloadmanager/releases/tag/v1.4.2",
        "published_at": "2026-12-10T10:00:00Z",
        "draft": false,
        "prerelease": false,
        "assets": [
            {
                "name": "ADM-1.4.2-windows-x64-setup.exe",
                "browser_download_url": "https://downloads.example/ADM-1.4.2-windows-x64-setup.exe",
                "size": 15728640,
                "content_type": "application/octet-stream"
            },
            {
                "name": "ADM-1.4.2-macos-arm64.dmg",
                "browser_download_url": "https://downloads.example/ADM-1.4.2-macos-arm64.dmg",
                "size": 18874368,
                "content_type": "application/x-apple-diskimage"
            },
            {
                "name": "ADM-1.4.2-linux-x86_64.AppImage",
                "browser_download_url": "https://downloads.example/ADM-1.4.2-linux-x86_64.AppImage",
                "size": 16777216,
                "content_type": "application/octet-stream"
            }
        ]
    })
    .to_string();

    // 1. Newer release detected with notes and platform asset
    let url_new = spawn_mock_release_server("200 OK", payload.clone()).await;
    let outcome = check_for_updates(Some(&url_new), "0.1.0")
        .await
        .expect("check_for_updates should succeed");
    match outcome {
        UpdateCheckOutcome::UpdateAvailable {
            info,
            checked_at_unix,
        } => {
            assert!(checked_at_unix > 0);
            assert_eq!(info.current_version, "0.1.0");
            assert_eq!(info.latest_version, "1.4.2");
            assert_eq!(info.tag_name, "v1.4.2");
            assert!(info.release_notes.contains("Faster segmented downloads"));
            assert_eq!(
                info.html_url,
                "https://github.com/adownloadmanager/adownloadmanager/releases/tag/v1.4.2"
            );
            assert!(info.asset_name.is_some());
            assert!(info.asset_download_url.is_some());
        }
        other => panic!("expected UpdateAvailable, got {other:?}"),
    }

    // 2. Same or newer current version reports UpToDate
    let url_same = spawn_mock_release_server("200 OK", payload).await;
    let same = check_for_updates(Some(&url_same), "1.4.2")
        .await
        .expect("up-to-date check should succeed");
    assert!(matches!(
        same,
        UpdateCheckOutcome::UpToDate {
            ref current_version,
            ref latest_version,
            ..
        } if current_version == "1.4.2" && latest_version == "1.4.2"
    ));

    // 3. HTTP error returns clean non-fatal Err
    let url_err = spawn_mock_release_server("503 Service Unavailable", "{}".into()).await;
    let err = check_for_updates(Some(&url_err), "0.1.0")
        .await
        .unwrap_err();
    assert!(err.contains("503"), "expected HTTP status in error: {err}");

    // 4. Unreachable endpoint returns clean non-fatal Err
    let net_err = check_for_updates(Some("http://127.0.0.1:1/nonexistent"), "0.1.0")
        .await
        .unwrap_err();
    assert!(!net_err.is_empty());
}

#[test]
fn open_release_url_validates_scheme_control_chars_and_avoids_cmd_on_windows() {
    assert!(
        validate_release_url(
            "https://github.com/adownloadmanager/adownloadmanager/releases/tag/v1.0.0"
        )
        .is_ok()
    );
    assert!(validate_release_url("http://127.0.0.1:8080/release").is_ok());

    // Reject non-http(s) schemes and control characters (\r, \n, \0)
    assert!(validate_release_url("javascript:alert(1)").is_err());
    assert!(validate_release_url("file:///etc/passwd").is_err());
    assert!(validate_release_url("https://example.com/a\r\n&calc.exe").is_err());
    assert!(validate_release_url("https://example.com/a\0b").is_err());
    assert!(validate_release_url("https://example.com/a\nb").is_err());

    // Windows MUST launch via rundll32.exe url.dll,FileProtocolHandler, never cmd.exe
    let (prog, args) = open_release_command_for_os("https://example.com/rel?a=1&b=2", "windows");
    assert_eq!(prog, "rundll32.exe");
    assert_eq!(
        args,
        vec![
            "url.dll,FileProtocolHandler".to_string(),
            "https://example.com/rel?a=1&b=2".to_string()
        ]
    );
    assert_ne!(prog, "cmd");
}
