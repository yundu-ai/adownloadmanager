use adm_desktop::ipc_client::{AdmWsClient, WsClientConfig, WsEvent};
use adm_desktop::prefs::{load_from_path, save_to_path, DesktopUiPrefs, ThemeMode};
use adm_desktop::state::DesktopState;
use adm_desktop::updater::{check_for_updates, TargetPlatform, UpdateCheckOutcome};
use adm_ipc::{AppSettings, MessageBody};
use adm_platform::exe_name;
use adm_store::{StoredTask, TaskStore};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};

static DAEMON_BIN_PATH: OnceLock<PathBuf> = OnceLock::new();

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

fn temp_test_dir(tag: &str) -> PathBuf {
    let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
    #[cfg(unix)]
    let base = PathBuf::from("/tmp");
    #[cfg(not(unix))]
    let base = std::env::temp_dir();
    let dir = base.join(format!("adm19_{tag}_{}_{short_id}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn count_entries_recursive(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            1 + if path.is_dir() {
                count_entries_recursive(&path)
            } else {
                0
            }
        })
        .sum()
}

fn list_entries_recursive(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(rel) = path.strip_prefix(base) {
                out.push(rel.display().to_string());
            }
            if path.is_dir() {
                walk(base, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn ensure_adm_daemon_bin() -> PathBuf {
    DAEMON_BIN_PATH
        .get_or_init(|| {
            let bin_name = exe_name("adm-daemon");
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .to_path_buf();
            let target_dir = std::env::var_os("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("target"));
            let debug_bin = target_dir.join("debug").join(&bin_name);
            if debug_bin.exists() {
                return debug_bin;
            }
            let release_bin = target_dir.join("release").join(&bin_name);
            if release_bin.exists() {
                return release_bin;
            }
            let status = Command::new(env!("CARGO"))
                .current_dir(&root)
                .args(["build", "-p", "adm-daemon", "--bin", "adm-daemon"])
                .status()
                .expect("failed to build adm-daemon");
            assert!(status.success() && debug_bin.exists(), "missing {}", debug_bin.display());
            debug_bin
        })
        .clone()
}

async fn reserve_ephemeral_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn configure_isolated_home(cmd: &mut Command, fake_home: &Path) {
    cmd.env("HOME", fake_home)
        .env("XDG_DATA_HOME", fake_home.join("xdg_data"))
        .env("XDG_RUNTIME_DIR", fake_home.join("xdg_runtime"))
        .env("LOCALAPPDATA", fake_home.join("local_app_data"))
        .env("USERPROFILE", fake_home)
        // The daemon's system-proxy probe shells out to `gsettings`, whose dconf
        // backend materializes `<XDG_RUNTIME_DIR>/dconf/user` in the isolated home.
        // That database belongs to GTK, not to Portable Mode state, so keep the
        // backend in memory and the leak assertions below stay meaningful.
        .env("GSETTINGS_BACKEND", "memory")
        .env_remove("ADM_DATA_DIR")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
}

async fn wait_for_portable_daemon_ready(data_dir: &Path, port: u16) -> String {
    let (token_path, db_path, lock_path) = (
        data_dir.join("ipc_token"),
        data_dir.join("adm.db"),
        data_dir.join("adm-daemon.lock"),
    );
    timeout(Duration::from_secs(12), async {
        loop {
            if token_path.exists() && db_path.exists() && lock_path.exists() {
                if let Ok(raw) = std::fs::read_to_string(&token_path) {
                    let tok = raw.trim().to_string();
                    if !tok.is_empty()
                        && tokio::net::TcpStream::connect(("127.0.0.1", port))
                            .await
                            .is_ok()
                    {
                        return tok;
                    }
                }
            }
            sleep(Duration::from_millis(80)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for adm-daemon in {}", data_dir.display()))
}

async fn spawn_mock_file_server(payload: Arc<Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let data = payload.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let total = data.len() as u64;
                if req.starts_with("HEAD ") {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nETag: \"portable-v1\"\r\nConnection: close\r\n\r\n"
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.shutdown().await;
                    return;
                }
                let range = req.lines().find_map(|line| {
                    let rest = line
                        .strip_prefix("range: bytes=")
                        .or_else(|| line.strip_prefix("Range: bytes="))?;
                    let (s, e) = rest.trim().split_once('-')?;
                    let start = s.parse::<u64>().ok()?;
                    let end = if e.is_empty() {
                        total - 1
                    } else {
                        e.parse::<u64>().ok()?.min(total - 1)
                    };
                    Some((start, end))
                });
                let (start, end, status) = match range {
                    Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                    None => (0, total - 1, "HTTP/1.1 200 OK"),
                };
                let slice = &data[start as usize..=end as usize];
                let hdr = format!(
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"portable-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(slice).await;
                let _ = sock.shutdown().await;
            });
        }
    });
    format!("http://{addr}/portable-fixture.bin")
}

#[tokio::test]
async fn portable_data_dir_e2e_isolates_files_runs_download_and_persists_across_restart() {
    let root = temp_test_dir("data_dir");
    let portable_dir = root.join("portable_data");
    let downloads_dir = portable_dir.join("downloads");
    let fake_home = root.join("fake_home");
    std::fs::create_dir_all(&downloads_dir).unwrap();
    std::fs::create_dir_all(&fake_home).unwrap();

    let daemon_bin = ensure_adm_daemon_bin();
    let port1 = reserve_ephemeral_port().await;

    // 1. Spawn real adm-daemon with `--data-dir <portable_dir>`
    let mut cmd1 = Command::new(&daemon_bin);
    configure_isolated_home(&mut cmd1, &fake_home);
    cmd1.args([
        "--data-dir", &portable_dir.display().to_string(),
        "serve", "--port", &port1.to_string(),
        "--download-dir", &downloads_dir.display().to_string(),
    ]);
    let mut daemon1 = ChildGuard::new(cmd1.spawn().expect("spawn portable adm-daemon #1"));
    let token = wait_for_portable_daemon_ready(&portable_dir, port1).await;

    // Persist desktop UI prefs strictly inside portable_dir
    let prefs_path = portable_dir.join("desktop_ui_prefs.json");
    let mut prefs = DesktopUiPrefs::default();
    prefs.theme = ThemeMode::Dark;
    prefs.last_update_check_unix = Some(1_765_000_000);
    save_to_path(&prefs_path, &prefs).unwrap();
    assert_eq!(load_from_path(&prefs_path), prefs);

    // Confirm ALL artifacts live under portable_dir and ZERO leaked into fake_home
    assert!(portable_dir.join("adm.db").exists());
    assert!(portable_dir.join("ipc_token").exists());
    assert!(portable_dir.join("adm-daemon.lock").exists());
    assert!(prefs_path.exists());
    #[cfg(unix)]
    assert!(portable_dir.join("adm-ipc-v1.sock").exists());
    assert_eq!(
        count_entries_recursive(&fake_home),
        0,
        "Portable Mode leaked entries into HOME: {:?}",
        list_entries_recursive(&fake_home)
    );

    // 2. Connect AdmWsClient via portable ipc_token & run a real download
    let payload: Vec<u8> = (0..(64 * 1024)).map(|i| ((i * 17 + 7) & 0xFF) as u8).collect();
    let file_url = spawn_mock_file_server(Arc::new(payload.clone())).await;

    let (client1, mut rx1) = AdmWsClient::start(WsClientConfig::with_token(port1, &token));
    let mut state1 = DesktopState::default();
    timeout(Duration::from_secs(6), async {
        while let Some(ev) = rx1.recv().await {
            if let WsEvent::Message(msg) = ev {
                let is_settings = matches!(msg, MessageBody::SettingsSnapshot { .. });
                state1.apply_message(msg);
                if is_settings { break; }
            }
        }
    })
    .await
    .expect("hydrate settings from portable daemon #1");

    let mut direct_settings = state1.settings.clone();
    direct_settings.proxy_mode = "direct".into();
    direct_settings.quick_update_interval_days = 14;
    let upd = client1
        .request(MessageBody::UpdateSettings { settings: direct_settings })
        .await
        .expect("UpdateSettings reply");
    assert!(matches!(upd, MessageBody::SettingsUpdated { .. }));

    let decision = client1
        .request(MessageBody::DownloadFile {
            url: file_url,
            filename: Some("portable_verified.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(4),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
            save_dir: Some(downloads_dir.display().to_string()),
            queue_id: None,
            start_now: Some(true),
            completion_action: None,
        })
        .await
        .expect("DownloadFile reply");
    let MessageBody::DownloadDecision { accepted: true, task_id: Some(task_id), .. } = decision
    else {
        panic!("expected accepted DownloadDecision, got {decision:?}");
    };

    timeout(Duration::from_secs(10), async {
        while let Some(ev) = rx1.recv().await {
            if let WsEvent::Message(msg) = ev {
                state1.apply_message(msg);
                if state1.tasks.get(&task_id).is_some_and(|t| t.status == "completed") {
                    break;
                }
            }
        }
    })
    .await
    .expect("portable download should complete");

    let output_path = state1.tasks.get(&task_id).unwrap().output_path.clone();
    assert_eq!(std::fs::read(&output_path).unwrap(), payload);

    // 3. Restart daemon on same portable_dir and verify persistence across restart
    client1.shutdown();
    daemon1.stop();
    sleep(Duration::from_millis(200)).await;

    let port2 = reserve_ephemeral_port().await;
    let mut cmd2 = Command::new(&daemon_bin);
    configure_isolated_home(&mut cmd2, &fake_home);
    cmd2.args([
        "--data-dir", &portable_dir.display().to_string(),
        "serve", "--port", &port2.to_string(),
        "--download-dir", &downloads_dir.display().to_string(),
    ]);
    let mut daemon2 = ChildGuard::new(cmd2.spawn().expect("spawn portable adm-daemon #2"));
    let token2 = wait_for_portable_daemon_ready(&portable_dir, port2).await;
    assert_eq!(token2, token, "portable ipc_token should persist across restarts");

    let (client2, _rx2) = AdmWsClient::start(WsClientConfig::with_token(port2, &token2));
    let MessageBody::TaskList { tasks } = client2.request(MessageBody::ListTasks).await.unwrap()
    else {
        panic!("expected TaskList");
    };
    let persisted = tasks.iter().find(|t| t.task_id == task_id).expect("persisted task");
    assert_eq!(persisted.filename, "portable_verified.bin");
    assert_eq!(persisted.status, "completed");

    let MessageBody::SettingsSnapshot { settings, .. } =
        client2.request(MessageBody::GetSettings).await.unwrap()
    else {
        panic!("expected SettingsSnapshot");
    };
    assert_eq!(settings.quick_update_interval_days, 14);
    assert_eq!(settings.proxy_mode, "direct");
    assert_eq!(
        count_entries_recursive(&fake_home),
        0,
        "Portable Mode leaked entries into HOME: {:?}",
        list_entries_recursive(&fake_home)
    );

    client2.shutdown();
    daemon2.stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn portable_flag_e2e_auto_creates_data_subdir_without_data_dir_flag() {
    let root = temp_test_dir("portable_flag");
    let bundle_dir = root.join("ADM-Portable");
    let fake_home = root.join("fake_home");
    std::fs::create_dir_all(&bundle_dir).unwrap();
    std::fs::create_dir_all(&fake_home).unwrap();

    // Real binary copy so current_exe() resolves strictly inside bundle_dir
    let src_bin = ensure_adm_daemon_bin();
    let bundled_bin = bundle_dir.join(exe_name("adm-daemon"));
    std::fs::copy(&src_bin, &bundled_bin).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bundled_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(bundle_dir.join("portable.flag"), b"").unwrap();

    let port = reserve_ephemeral_port().await;
    let mut cmd = Command::new(&bundled_bin);
    configure_isolated_home(&mut cmd, &fake_home);
    cmd.args(["serve", "--port", &port.to_string()]);
    let mut daemon = ChildGuard::new(cmd.spawn().expect("spawn portable.flag adm-daemon"));

    let expected_data_dir = bundle_dir.join("data");
    let token = wait_for_portable_daemon_ready(&expected_data_dir, port).await;
    assert!(expected_data_dir.join("adm.db").exists());
    assert!(expected_data_dir.join("ipc_token").exists());
    assert!(expected_data_dir.join("adm-daemon.lock").exists());
    #[cfg(unix)]
    assert!(expected_data_dir.join("adm-ipc-v1.sock").exists());

    let (client, _rx) = AdmWsClient::start(WsClientConfig::with_token(port, &token));
    let diag = client.request(MessageBody::GetDiagnostics).await.unwrap();
    assert!(matches!(
        diag,
        MessageBody::DiagnosticsReport { ref report } if report.daemon_ok && report.ws_ok
    ));
    assert_eq!(
        count_entries_recursive(&fake_home),
        0,
        "Portable Mode leaked entries into HOME: {:?}",
        list_entries_recursive(&fake_home)
    );

    client.shutdown();
    daemon.stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn quick_update_mock_github_api_e2e_parses_release_and_preserves_sqlite_data() {
    let root = temp_test_dir("quick_update");
    let db_path = root.join("adm.db");

    // 1. Seed a real SQLite DB with an existing task + custom settings
    {
        let store = TaskStore::open(&db_path).unwrap();
        let mut settings = AppSettings::default();
        settings.default_max_connections = 12;
        settings.quick_update_interval_days = 10;
        store.save_settings(&settings).unwrap();
        store
            .upsert_task(&StoredTask {
                task_id: "existing-task-1".into(),
                url: "https://example.org/archive.zip".into(),
                filename: "archive.zip".into(),
                output_path: root.join("archive.zip").display().to_string(),
                category: "Compressed".into(),
                queue_id: "main".into(),
                queue_order: 0,
                task_kind: "file".into(),
                status: "completed".into(),
                downloaded_bytes: 1024,
                total_bytes: Some(1024),
                total_splits: 1,
                max_connections: 8,
                speed_limit_bps: None,
                headers: HashMap::new(),
                method: "GET".into(),
                post_body_b64: None,
                referer: None,
                description: Some("Must survive Quick Update".into()),
                expected_checksum: None, actual_checksum: None, checksum_status: None,
                post_process_result: None, media_selection_json: None, last_attempt_at: None,
                retry_count: 0, ignore_quota: false, force_sync_without_validator: false,
                completion_action: Default::default(), is_live_recording: false,
                recorded_duration_secs: 0, server_last_modified: None, server_etag: None,
                subtitle_attachments_json: None, open_publish_draft_on_complete: false,
                created_at: 1_765_000_000, updated_at: 1_765_000_000,
            })
            .unwrap();
    }

    // 2. Start local mock GitHub Releases API server returning v9.9.9
    let release_json = serde_json::json!({
        "tag_name": "v9.9.9",
        "name": "ADM v9.9.9 Release",
        "body": "### What's New\n- Three-OS installer packages\n- Zero-config Portable Mode\n- Full SQLite preservation",
        "html_url": "https://github.com/adownloadmanager/adownloadmanager/releases/tag/v9.9.9",
        "published_at": "2026-12-12T08:00:00Z",
        "assets": [
            { "name": "SHA256SUMS.txt", "browser_download_url": "https://example.org/SHA256SUMS.txt", "size": 256, "content_type": "text/plain" },
            { "name": "ADM-9.9.9-windows-x64-setup.exe", "browser_download_url": "https://example.org/ADM-9.9.9-windows-x64-setup.exe", "size": 14500000, "content_type": "application/octet-stream" },
            { "name": "ADM-9.9.9-macos-arm64.dmg", "browser_download_url": "https://example.org/ADM-9.9.9-macos-arm64.dmg", "size": 17200000, "content_type": "application/x-apple-diskimage" },
            { "name": "ADM-9.9.9-linux-x86_64.AppImage", "browser_download_url": "https://example.org/ADM-9.9.9-linux-x86_64.AppImage", "size": 15900000, "content_type": "application/octet-stream" }
        ]
    })
    .to_string();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{release_json}",
                release_json.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });
    let mock_url = format!("http://{addr}/repos/adownloadmanager/adownloadmanager/releases/latest");

    // 3. Check updates and assert version, changelog, and platform asset match
    let outcome = check_for_updates(Some(&mock_url), "0.1.0").await.unwrap();
    let UpdateCheckOutcome::UpdateAvailable { info, .. } = outcome else {
        panic!("expected UpdateAvailable, got {outcome:?}");
    };
    assert_eq!(info.latest_version, "9.9.9");
    assert_eq!(info.tag_name, "v9.9.9");
    assert!(info.release_notes.contains("Zero-config Portable Mode"));

    let expected_suffix = match TargetPlatform::current() {
        TargetPlatform::Windows => ".exe",
        TargetPlatform::MacOs => ".dmg",
        TargetPlatform::Linux => ".AppImage",
    };
    let asset_name = info.asset_name.expect("platform asset matched");
    assert!(asset_name.ends_with(expected_suffix), "got {asset_name}");
    assert!(info.asset_download_url.unwrap().contains(&asset_name));

    // 4. Confirm existing SQLite DB tasks & custom settings stay intact
    let reopened = TaskStore::open(&db_path).unwrap();
    let loaded_settings = reopened.load_settings().unwrap();
    assert_eq!(loaded_settings.default_max_connections, 12);
    assert_eq!(loaded_settings.quick_update_interval_days, 10);
    let tasks = reopened.list_tasks().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].task_id, "existing-task-1");
    assert_eq!(tasks[0].description.as_deref(), Some("Must survive Quick Update"));

    let _ = std::fs::remove_dir_all(&root);
}
