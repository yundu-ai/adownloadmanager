mod common;

use adm_core::{compute_file_checksum, ChecksumAlgorithm};
use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::MessageBody;
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use common::{
    connect_ws, list_tasks, make_payload, send_req, spawn_mock_range_server, temp_test_dir,
    wait_for_tasks_completed,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::time::{sleep, Duration};

async fn spawn_daemon_with_platform(
    download_dir: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager, Arc<FakeOsPlatform>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let platform = Arc::new(FakeOsPlatform::new());
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        download_dir,
        token.to_string(),
        addr.port(),
        store,
        platform.clone(),
    )
    .unwrap();
    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });
    (addr, mgr, platform)
}

#[tokio::test]
async fn verifies_md5_sha1_sha256_pass_and_mismatch_on_completed_task() {
    let dir = temp_test_dir("t10_checksum");
    let token = "tok_t10_hash";
    let (addr, _mgr, _platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(101, 48 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 0, 0).await;

    // Precompute independent reference digests from a reference copy of the payload.
    let ref_file = dir.join("ref.bin");
    std::fs::write(&ref_file, payload.as_ref()).unwrap();
    let expected_md5 = compute_file_checksum(&ref_file, ChecksumAlgorithm::Md5).unwrap();
    let expected_sha1 = compute_file_checksum(&ref_file, ChecksumAlgorithm::Sha1).unwrap();
    let expected_sha256 = compute_file_checksum(&ref_file, ChecksumAlgorithm::Sha256).unwrap();

    let mut ws = connect_ws(addr, token).await;
    let dec = send_req(
        &mut ws,
        1,
        MessageBody::DownloadFile {
            url,
            filename: Some("verified.zip".into()),
            headers: HashMap::new(),
            max_connections: Some(2),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: Some(format!("sha256:{expected_sha256}")),
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        task_id: Some(task_id),
        ..
    } = dec.body
    else {
        panic!("expected task_id");
    };

    wait_for_tasks_completed(&mut ws, std::slice::from_ref(&task_id), Duration::from_secs(10))
        .await;
    sleep(Duration::from_millis(120)).await;

    // Auto-verification on completion recorded SHA-256 verified!
    let mut seq = 2u64;
    let tasks = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(tasks[0].checksum_status.as_deref(), Some("verified"));
    assert_eq!(
        tasks[0].actual_checksum.as_deref(),
        Some(format!("sha256:{expected_sha256}").as_str())
    );

    // Explicit MD5 verify -> verified.
    seq += 1;
    let res_md5 = send_req(
        &mut ws,
        seq,
        MessageBody::VerifyTaskChecksum {
            task_id: task_id.clone(),
            expected_checksum: Some(expected_md5.clone()),
            algorithm: None,
        },
    )
    .await;
    assert!(matches!(
        res_md5.body,
        MessageBody::ChecksumResult {
            ref algorithm,
            ref actual,
            ref status,
            ..
        } if algorithm == "md5" && actual == &expected_md5 && status == "verified"
    ));

    // Explicit SHA-1 verify -> verified.
    seq += 1;
    let res_sha1 = send_req(
        &mut ws,
        seq,
        MessageBody::VerifyTaskChecksum {
            task_id: task_id.clone(),
            expected_checksum: Some(format!("sha1:{expected_sha1}")),
            algorithm: None,
        },
    )
    .await;
    assert!(matches!(
        res_sha1.body,
        MessageBody::ChecksumResult {
            ref algorithm,
            ref actual,
            ref status,
            ..
        } if algorithm == "sha1" && actual == &expected_sha1 && status == "verified"
    ));

    // Explicit wrong SHA-256 -> mismatch.
    let wrong_sha256 = "0".repeat(64);
    seq += 1;
    let res_bad = send_req(
        &mut ws,
        seq,
        MessageBody::VerifyTaskChecksum {
            task_id: task_id.clone(),
            expected_checksum: Some(wrong_sha256),
            algorithm: None,
        },
    )
    .await;
    assert!(matches!(
        res_bad.body,
        MessageBody::ChecksumResult {
            ref status,
            ..
        } if status == "mismatch"
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn completion_triggers_os_notification_and_post_process_command() {
    let dir = temp_test_dir("t10_notify_post");
    let token = "tok_t10_post";
    let (addr, _mgr, platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(102, 24 * 1024));
    let url = spawn_mock_range_server(payload, 0, 0).await;

    let mut ws = connect_ws(addr, token).await;
    let snap = send_req(&mut ws, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };

    // Create a portable helper script that logs its received arguments to verify placeholder
    // expansion without shell injection.
    let marker = dir.join("post_args.txt");
    #[cfg(unix)]
    let template = {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join("hook.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf '%s|%s|%s' \"$1\" \"$2\" \"$3\" > \"{}\"\n",
                marker.display()
            ),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();
        format!("\"{}\" {{file}} {{dir}} {{category}}", script.display())
    };
    #[cfg(windows)]
    let template = {
        let script = dir.join("hook.cmd");
        std::fs::write(
            &script,
            format!("@echo off\r\necho %~1^|%~2^|%~3>\"{}\"\r\n", marker.display()),
        )
        .unwrap();
        format!("\"{}\" {{file}} {{dir}} {{category}}", script.display())
    };

    settings.notifications_enabled = true;
    settings.notification_sound = true;
    settings.post_process_enabled = true;
    settings.post_process_command = template;
    let _ = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;

    let fname = "pack;safe name.zip";
    let dec = send_req(
        &mut ws,
        3,
        MessageBody::DownloadFile {
            url,
            filename: Some(fname.into()),
            headers: HashMap::new(),
            max_connections: Some(2),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        task_id: Some(task_id),
        ..
    } = dec.body
    else {
        panic!("expected task_id");
    };

    wait_for_tasks_completed(&mut ws, std::slice::from_ref(&task_id), Duration::from_secs(10))
        .await;

    // Wait for async post-process hook to finish and record result.
    let mut seq = 10u64;
    let mut recorded_result = None;
    for _ in 0..30 {
        let tasks = list_tasks(&mut ws, &mut seq).await;
        if let Some(res) = tasks[0].post_process_result.clone() {
            recorded_result = Some(res);
            break;
        }
        sleep(Duration::from_millis(80)).await;
    }

    assert_eq!(recorded_result.as_deref(), Some("ok (exit 0)"));

    let expected_file = dir.join("Compressed").join(fname);
    let expected_dir = dir.join("Compressed");
    let logged = std::fs::read_to_string(&marker).unwrap();
    assert_eq!(
        logged.trim(),
        format!(
            "{}|{}|Compressed",
            expected_file.display(),
            expected_dir.display()
        )
    );

    let actions = platform.actions();
    assert!(
        actions.iter().any(|a| matches!(
            a,
            PlatformAction::NotifyCompletion {
                sound: true,
                target_path: Some(p),
                ..
            } if p == &expected_file
        )),
        "expected NotifyCompletion action with sound=true and output path, got {actions:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
