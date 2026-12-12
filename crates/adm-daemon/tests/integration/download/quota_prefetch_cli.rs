use adm_daemon::{run_local_ipc_server_at, DownloadManager};
use adm_ipc::{
    DownloadQuotaConfig, MessageBody, OfferAction, QueueType, TaskCompletionAction,
};
use adm_platform::{AntivirusPreset, FakeOsPlatform, PlatformAction, PowerAction};
use adm_store::TaskStore;
use crate::common::{
    connect_ws, count_prefetch_tmp_files, get_settings_ws, list_tasks, make_payload, offer_get_ws,
    respond_offer_ws, send_req, spawn_daemon_with_clock_and_platform,
    spawn_inspectable_range_server, submit_file_ws, temp_test_dir, update_settings_ws,
    wait_for_offer_prefetch, wait_for_status,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::process::Command;
use tokio::time::{sleep, timeout, Duration};

struct DataDirResetGuard;
impl Drop for DataDirResetGuard {
    fn drop(&mut self) {
        adm_platform::init_data_dir_override(None);
    }
}

#[tokio::test]
async fn sliding_quota_pauses_rolls_over_persists_restart_and_honors_exempt_and_user_paused() {
    let dir = temp_test_dir("v2_08_quota");
    let db_path = dir.join("adm_quota.db");
    let token = "tok_v2_08_quota";
    let main_payload = make_payload(11, 192 * 1024);
    let exempt_payload = make_payload(22, 48 * 1024);
    let (base, _) = spawn_inspectable_range_server(
        HashMap::from([
            ("/big.bin".into(), main_payload.clone()),
            ("/exempt.bin".into(), exempt_payload.clone()),
            ("/manual.bin".into(), make_payload(33, 32 * 1024)),
        ]),
        15,
    )
    .await;

    let store1 = TaskStore::open(&db_path).unwrap();
    let (addr1, mgr1, clock1, _) =
        spawn_daemon_with_clock_and_platform(dir.join("dl"), store1, token).await;
    clock1.set_from_unix_secs(1_790_000_100);
    mgr1.set_quota_test_override(64 * 1024, 2);

    let mut ws1 = connect_ws(addr1, token).await;
    let mut seq = 0u64;
    let mut settings = get_settings_ws(&mut ws1, &mut seq).await;
    settings.download_quota = DownloadQuotaConfig {
        enabled: true,
        limit_mb: 1,
        window_hours: 1,
    };
    update_settings_ws(&mut ws1, &mut seq, settings).await;

    // User-paused task must NEVER be auto-resumed by quota rollover.
    let manual_id = submit_file_ws(&mut ws1, &mut seq, format!("{base}/manual.bin"), "manual.bin", Some(false)).await;
    let big_id = submit_file_ws(&mut ws1, &mut seq, format!("{base}/big.bin"), "big.bin", Some(true)).await;

    let paused_big = wait_for_status(&mut ws1, &mut seq, &big_id, "quota_paused", Duration::from_secs(6)).await;
    assert!(paused_big.downloaded_bytes >= 64 * 1024);
    assert!(paused_big.downloaded_bytes < main_payload.len() as u64);

    seq += 1;
    let q_rep = send_req(&mut ws1, seq, MessageBody::GetQuotaStatus).await;
    let used_before_exempt = match q_rep.body {
        MessageBody::QuotaStatus {
            enabled, used_bytes, limit_bytes, remaining_bytes, window_secs, reset_in_secs,
            quota_paused_task_ids,
        } => {
            assert!(enabled);
            assert_eq!(limit_bytes, 64 * 1024);
            assert_eq!(window_secs, 2);
            assert!(used_bytes >= 64 * 1024);
            assert_eq!(remaining_bytes, 0);
            assert!(reset_in_secs >= 1 && reset_in_secs <= 2);
            assert!(quota_paused_task_ids.contains(&big_id));
            assert!(!quota_paused_task_ids.contains(&manual_id));
            used_bytes
        }
        other => panic!("expected QuotaStatus, got {other:?}"),
    };

    // New non-exempt task enters quota_paused; toggling ignore_quota=true resumes without consuming quota.
    let exempt_id = submit_file_ws(&mut ws1, &mut seq, format!("{base}/exempt.bin"), "exempt.bin", Some(true)).await;
    wait_for_status(&mut ws1, &mut seq, &exempt_id, "quota_paused", Duration::from_secs(3)).await;

    seq += 1;
    let upd = send_req(
        &mut ws1,
        seq,
        MessageBody::UpdateTaskProperties {
            task_id: exempt_id.clone(),
            url: None, filename: None, save_dir: None, referer: None,
            description: None, headers: None, speed_limit_bps: None,
            expected_checksum: None, force_sync_without_validator: None,
            ignore_quota: Some(true),
        },
    )
    .await;
    assert!(matches!(upd.body, MessageBody::Ack { ok: true, .. }));
    let done_exempt = wait_for_status(&mut ws1, &mut seq, &exempt_id, "completed", Duration::from_secs(6)).await;
    assert!(done_exempt.ignore_quota);
    assert_eq!(std::fs::read(&done_exempt.output_path).unwrap(), exempt_payload);

    seq += 1;
    if let MessageBody::QuotaStatus { used_bytes, .. } = send_req(&mut ws1, seq, MessageBody::GetQuotaStatus).await.body {
        assert_eq!(used_bytes, used_before_exempt, "exempt task must not consume quota");
    } else {
        panic!("expected QuotaStatus");
    }

    // Restart daemon against same SQLite DB within the same sliding window -> quota persists.
    drop(ws1);
    drop(mgr1);
    let store2 = TaskStore::open(&db_path).unwrap();
    let (addr2, mgr2, clock2, _) =
        spawn_daemon_with_clock_and_platform(dir.join("dl"), store2, token).await;
    clock2.set_from_unix_secs(1_790_000_101);
    mgr2.set_quota_test_override(64 * 1024, 2);

    let mut ws2 = connect_ws(addr2, token).await;
    seq += 1;
    if let MessageBody::QuotaStatus { used_bytes, remaining_bytes, quota_paused_task_ids, .. } =
        send_req(&mut ws2, seq, MessageBody::GetQuotaStatus).await.body
    {
        assert!(used_bytes >= 64 * 1024, "SQLite must preserve quota across restart");
        assert_eq!(remaining_bytes, 0);
        assert!(quota_paused_task_ids.contains(&big_id));
    } else {
        panic!("expected QuotaStatus after restart");
    }

    // Slide window by 2s -> bucket rolls out -> auto-resumes quota_paused task for another 64 KiB slice!
    clock2.advance_secs(2);
    mgr2.tick_queue_schedules().await;
    let paused_big_2 = timeout(Duration::from_secs(6), async {
        loop {
            let cur = list_tasks(&mut ws2, &mut seq).await;
            let t = cur.into_iter().find(|t| t.task_id == big_id).unwrap();
            if t.status == "quota_paused" && t.downloaded_bytes > paused_big.downloaded_bytes {
                return t;
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("sliding window rollover must auto-resume big.bin and advance from checkpoint");
    assert!(paused_big_2.downloaded_bytes >= 128 * 1024);

    // Disabling quota via UpdateSettings immediately auto-resumes quota_paused task to completion.
    let mut cfg2 = get_settings_ws(&mut ws2, &mut seq).await;
    cfg2.download_quota.enabled = false;
    update_settings_ws(&mut ws2, &mut seq, cfg2).await;

    let done_big = wait_for_status(&mut ws2, &mut seq, &big_id, "completed", Duration::from_secs(8)).await;
    assert_eq!(std::fs::read(&done_big.output_path).unwrap(), main_payload);

    let final_tasks = list_tasks(&mut ws2, &mut seq).await;
    let manual_t = final_tasks.iter().find(|t| t.task_id == manual_id).unwrap();
    assert_eq!(manual_t.status, "paused", "user-paused task must never auto-resume");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn offer_prefetch_handles_full_zero_extra_http_partial_range_handoff_and_cleanup() {
    let dir = temp_test_dir("v2_08_prefetch");
    let temp_buf_dir = dir.join("temp_buf");
    let token = "tok_v2_08_prefetch";
    let small_payload = make_payload(44, 32 * 1024);
    let large_payload = make_payload(55, 256 * 1024);
    let (base, srv) = spawn_inspectable_range_server(
        HashMap::from([
            ("/small.bin".into(), small_payload.clone()),
            ("/large.bin".into(), large_payload.clone()),
            ("/reject.bin".into(), make_payload(66, 32 * 1024)),
            ("/later.bin".into(), make_payload(77, 32 * 1024)),
            ("/expire.bin".into(), make_payload(88, 32 * 1024)),
        ]),
        0,
    )
    .await;

    let store = TaskStore::open_in_memory().unwrap();
    let (addr, mgr, clock, _) =
        spawn_daemon_with_clock_and_platform(dir.join("dl"), store, token).await;
    clock.set_from_unix_secs(1_790_100_000);
    mgr.set_offer_prefetch_max_bytes_override(Some(64 * 1024));
    mgr.set_offer_ttl_secs_override(Some(5));

    let mut ws = connect_ws(addr, token).await;
    let mut seq = 0u64;
    let mut cfg = get_settings_ws(&mut ws, &mut seq).await;
    cfg.offer_prefetch_enabled = true;
    cfg.temp_download_dir = temp_buf_dir.display().to_string();
    update_settings_ws(&mut ws, &mut seq, cfg).await;

    // 1. Full prefetch -> StartNow issues ZERO extra HTTP requests.
    let oid_small = offer_get_ws(&mut ws, &mut seq, 101, format!("{base}/small.bin"), "small.bin").await;
    let pref_small = wait_for_offer_prefetch(&mut ws, &mut seq, &oid_small, "completed", Duration::from_secs(4)).await;
    assert_eq!(pref_small.prefetched_bytes, small_payload.len() as u64);

    let hits_before_start = srv.count();
    respond_offer_ws(&mut ws, &mut seq, oid_small, OfferAction::StartNow).await;
    let tasks = list_tasks(&mut ws, &mut seq).await;
    let t_small = tasks.iter().find(|t| t.filename == "small.bin").unwrap();
    assert_eq!(t_small.status, "completed");
    assert_eq!(std::fs::read(&t_small.output_path).unwrap(), small_payload);
    assert_eq!(srv.count(), hits_before_start, "full prefetch StartNow must make ZERO extra HTTP requests");
    assert_eq!(count_prefetch_tmp_files(&temp_buf_dir), 0);

    // 2. Partial prefetch [0..64KiB) of 256KiB Range file -> engine fetches ONLY [64KiB..256KiB).
    let oid_large = offer_get_ws(&mut ws, &mut seq, 102, format!("{base}/large.bin"), "large.bin").await;
    let pref_large = wait_for_offer_prefetch(&mut ws, &mut seq, &oid_large, "buffered", Duration::from_secs(4)).await;
    assert_eq!(pref_large.prefetched_bytes, 64 * 1024);

    let req_idx_before_start = srv.count();
    respond_offer_ws(&mut ws, &mut seq, oid_large, OfferAction::StartNow).await;
    let large_tid = list_tasks(&mut ws, &mut seq)
        .await
        .into_iter()
        .find(|t| t.filename == "large.bin")
        .unwrap()
        .task_id;
    let done_large = wait_for_status(&mut ws, &mut seq, &large_tid, "completed", Duration::from_secs(6)).await;
    assert_eq!(std::fs::read(&done_large.output_path).unwrap(), large_payload);

    let bulk_reqs: Vec<_> = srv.snapshot()[req_idx_before_start..]
        .iter()
        .filter(|r| r.path == "/large.bin" && r.range != Some((0, 0)))
        .cloned()
        .collect();
    assert!(!bulk_reqs.is_empty(), "work-stealing must fetch remaining tail bytes");
    for r in bulk_reqs {
        let (start, _) = r.range.expect("expected Range request for tail");
        assert!(start >= 64 * 1024, "must never re-fetch prefetched [0..64KiB), got {:?}", r.range);
    }

    // 3. Reject, DownloadLater, and Expiry all delete temp prefetch buffers immediately.
    for (idx, (path, action)) in [
        ("/reject.bin", Some(OfferAction::Reject)),
        ("/later.bin", Some(OfferAction::DownloadLater)),
        ("/expire.bin", None),
    ]
    .into_iter()
    .enumerate()
    {
        let fname = path.trim_start_matches('/');
        let oid = offer_get_ws(&mut ws, &mut seq, 200 + idx as i64, format!("{base}{path}"), fname).await;
        wait_for_offer_prefetch(&mut ws, &mut seq, &oid, "completed", Duration::from_secs(4)).await;
        assert_eq!(count_prefetch_tmp_files(&temp_buf_dir), 1);

        if let Some(act) = action {
            respond_offer_ws(&mut ws, &mut seq, oid, act).await;
        } else {
            clock.advance_secs(10);
            mgr.tick_queue_schedules().await;
        }
        assert_eq!(count_prefetch_tmp_files(&temp_buf_dir), 0, "buffer must be deleted for {path}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn diagnostics_exposes_antivirus_presets_and_post_process_expands_idm_file_placeholder() {
    let dir = temp_test_dir("v2_08_av_pp");
    let marker = dir.join("av_scanned_path.txt");
    let token = "tok_v2_08_av";
    let payload = make_payload(99, 8 * 1024);
    let (base, _) =
        spawn_inspectable_range_server(HashMap::from([("/scan.bin".into(), payload)]), 0).await;

    let store = TaskStore::open_in_memory().unwrap();
    let (addr, _mgr, _clock, platform) =
        spawn_daemon_with_clock_and_platform(dir.join("dl"), store, token).await;
    platform.set_antivirus_presets(vec![AntivirusPreset {
        id: "windows_defender".into(),
        name: "Windows Defender".into(),
        executable_path: PathBuf::from(r"C:\Program Files\Windows Defender\MpCmdRun.exe"),
        args_template: "-Scan -ScanType 3 -File \"[File]\"".into(),
    }]);

    let mut ws = connect_ws(addr, token).await;
    let mut seq = 1u64;
    let diag = send_req(&mut ws, seq, MessageBody::GetDiagnostics).await;
    let MessageBody::DiagnosticsReport { report } = diag.body else {
        panic!("expected DiagnosticsReport");
    };
    assert_eq!(report.antivirus_presets.len(), 1);
    assert_eq!(report.antivirus_presets[0].id, "windows_defender");
    assert!(report.antivirus_presets[0].args_template.contains("[File]"));

    let mut cfg = get_settings_ws(&mut ws, &mut seq).await;
    cfg.post_process_enabled = true;
    #[cfg(unix)]
    {
        cfg.post_process_command =
            format!("sh -c 'printf \"%s\" \"$1\" > \"{}\"' _ \"[File]\"", marker.display());
    }
    #[cfg(windows)]
    {
        cfg.post_process_command = format!("cmd /C echo [File] > \"{}\"", marker.display());
    }
    update_settings_ws(&mut ws, &mut seq, cfg).await;

    let tid = submit_file_ws(&mut ws, &mut seq, format!("{base}/scan.bin"), "safe; report 1.bin", Some(true)).await;
    let done = wait_for_status(&mut ws, &mut seq, &tid, "completed", Duration::from_secs(5)).await;
    timeout(Duration::from_secs(5), async {
        loop {
            let cur = list_tasks(&mut ws, &mut seq).await;
            if cur.iter().find(|t| t.task_id == tid).unwrap().post_process_result.as_deref() == Some("ok (exit 0)") {
                break;
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("post-process command with [File] placeholder must succeed");

    assert_eq!(std::fs::read_to_string(&marker).unwrap().trim(), done.output_path);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn cli_binary_supports_dir_queue_queued_only_headers_exit_on_complete_and_queue_cmds() {
    let _reset = DataDirResetGuard;
    // Keep Unix domain socket path well below macOS 104-byte SUN_LEN limit.
    #[cfg(unix)]
    let dir = PathBuf::from(format!("/tmp/adm8_cli_{}", std::process::id()));
    #[cfg(not(unix))]
    let dir = temp_test_dir("v2_08_cli");
    let _ = std::fs::remove_dir_all(&dir);
    let data_dir = dir.join("d");
    let custom_dir = dir.join("out");
    std::fs::create_dir_all(&data_dir).unwrap();
    #[cfg(unix)]
    let endpoint = data_dir.join("adm-ipc-v1.sock").display().to_string();
    #[cfg(not(unix))]
    let endpoint = {
        adm_platform::init_data_dir_override(Some(data_dir.clone()));
        let ep = adm_platform::local_socket_endpoint();
        adm_platform::init_data_dir_override(None);
        ep
    };

    let f1 = make_payload(101, 16 * 1024);
    let f2 = make_payload(102, 12 * 1024);
    let (base, srv) = spawn_inspectable_range_server(
        HashMap::from([
            ("/cli_queued.bin".into(), f1.clone()),
            ("/cli_exit.bin".into(), f2.clone()),
            ("/clip.m3u8".into(), b"#EXTM3U\n#EXT-X-ENDLIST\n".to_vec()),
        ]),
        0,
    )
    .await;

    let platform = Arc::new(FakeOsPlatform::new());
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.join("default_dl"), "tok_cli".into(), 0, store, platform.clone(),
    )
    .unwrap();
    mgr.set_power_countdown_secs(0);
    mgr.create_queue("Night Queue".into(), Some(2), QueueType::Download, None).await.unwrap();

    let ipc_mgr = mgr.clone();
    let ep_bg = endpoint.clone();
    tokio::spawn(async move {
        let _ = run_local_ipc_server_at(&ep_bg, ipc_mgr).await;
    });
    sleep(Duration::from_millis(80)).await;

    let bin = env!("CARGO_BIN_EXE_adm-daemon");
    async fn run_cli(bin: &str, data_dir: &Path, args: &[&str]) -> serde_json::Value {
        let out = Command::new(bin)
            .arg("--data-dir")
            .arg(data_dir)
            .args(args)
            .output()
            .await
            .unwrap();
        assert!(
            out.status.success(),
            "CLI {:?} failed: stderr={}\nstdout={}",
            args,
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    let stop_json = run_cli(bin, &data_dir, &["queue", "stop", "Night Queue"]).await;
    let night = stop_json["queues"].as_array().unwrap().iter().find(|q| q["name"] == "Night Queue").unwrap();
    assert_eq!(night["running"], false);
    assert!(run_cli(bin, &data_dir, &["queue", "list"]).await["queues"].as_array().unwrap().len() >= 2);

    let url1 = format!("{base}/cli_queued.bin");
    let dir_arg = custom_dir.display().to_string();
    let queued_json = run_cli(
        bin,
        &data_dir,
        &[
            "download", &url1, "--dir", &dir_arg, "--queue", "Night Queue", "--queued-only",
            "--header", "X-Custom-A: alpha", "--header", "X-Custom-B: beta:42",
        ],
    )
    .await;
    let q_tid = queued_json["task_id"].as_str().unwrap().to_string();
    assert_eq!(queued_json["status"], "queued");

    let qt = mgr.list_tasks_snapshot().await.into_iter().find(|t| t.task_id == q_tid).unwrap();
    assert_eq!(qt.status, "paused");
    assert_eq!(qt.queue_id, night["queue_id"].as_str().unwrap());
    assert!(Path::new(&qt.output_path).starts_with(&custom_dir));
    assert_eq!(srv.count(), 0, "--queued-only must not start downloading");

    let start_json = run_cli(bin, &data_dir, &["queue", "start", "Night Queue"]).await;
    assert_eq!(
        start_json["queues"].as_array().unwrap().iter().find(|q| q["name"] == "Night Queue").unwrap()["running"],
        true
    );
    timeout(Duration::from_secs(5), async {
        loop {
            if mgr.list_tasks_snapshot().await.iter().any(|t| t.task_id == q_tid && t.status == "completed") {
                break;
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("queued task must complete after queue start");
    assert_eq!(std::fs::read(custom_dir.join("cli_queued.bin")).unwrap(), f1);
    assert!(srv.snapshot().iter().any(|r| {
        r.path == "/cli_queued.bin"
            && r.headers.get("x-custom-a").map(String::as_str) == Some("alpha")
            && r.headers.get("x-custom-b").map(String::as_str) == Some("beta:42")
    }));

    let m_url = format!("{base}/clip.m3u8");
    let media_json = run_cli(
        bin,
        &data_dir,
        &[
            "media", &m_url, "-f", "clip.mp4", "--dir", &dir_arg, "--queue", "Night Queue",
            "--queued-only", "--header", "X-Media-Key: ok",
        ],
    )
    .await;
    let m_tid = media_json["task_id"].as_str().unwrap().to_string();
    let mt = mgr.list_tasks_snapshot().await.into_iter().find(|t| t.task_id == m_tid).unwrap();
    assert_eq!(mt.status, "paused");
    assert_eq!(mt.queue_id, night["queue_id"].as_str().unwrap());
    assert!(Path::new(&mt.output_path).starts_with(&custom_dir));
    assert_eq!(mt.headers.get("X-Media-Key").map(String::as_str), Some("ok"));

    let url2 = format!("{base}/cli_exit.bin");
    let exit_json = run_cli(
        bin,
        &data_dir,
        &["download", &url2, "--dir", &dir_arg, "--exit-on-complete"],
    )
    .await;
    assert_eq!(exit_json["status"], "completed");
    let exit_tid = exit_json["task_id"].as_str().unwrap().to_string();
    let et = mgr.list_tasks_snapshot().await.into_iter().find(|t| t.task_id == exit_tid).unwrap();
    assert_eq!(et.completion_action, TaskCompletionAction::ExitApp);
    assert_eq!(std::fs::read(custom_dir.join("cli_exit.bin")).unwrap(), f2);

    timeout(Duration::from_secs(3), async {
        loop {
            if platform.actions().contains(&PlatformAction::Power(PowerAction::ExitApp)) {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("--exit-on-complete must trigger ExitApp completion action");

    let _ = std::fs::remove_dir_all(&dir);
}
