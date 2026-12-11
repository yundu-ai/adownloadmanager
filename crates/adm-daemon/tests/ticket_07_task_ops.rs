mod common;

use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::MessageBody;
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::{StoredQueue, TaskStore};
use common::{
    connect_ws, list_tasks, make_payload, send_req, spawn_mock_range_server, temp_test_dir,
    wait_for_tasks_completed,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::time::Duration;

async fn spawn_daemon_with_platform(
    download_dir: PathBuf,
    store: TaskStore,
    token: &str,
) -> (SocketAddr, DownloadManager, Arc<FakeOsPlatform>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let platform = Arc::new(FakeOsPlatform::new());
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
async fn open_file_and_reveal_in_folder_invoke_os_platform_contract() {
    let dir = temp_test_dir("t07_open");
    let token = "tok_t07_open";
    let store = TaskStore::open_in_memory().unwrap();
    let (addr, _mgr, platform) = spawn_daemon_with_platform(dir.clone(), store, token).await;
    let payload = Arc::new(make_payload(71, 24 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 0, 0).await;

    let mut ws = connect_ws(addr, token).await;
    let dec = send_req(
        &mut ws,
        1,
        MessageBody::DownloadFile {
            url,
            filename: Some("manual.pdf".into()),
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
        accepted: true,
        task_id: Some(task_id),
        ..
    } = dec.body
    else {
        panic!("expected accepted DownloadFile");
    };

    wait_for_tasks_completed(&mut ws, std::slice::from_ref(&task_id), Duration::from_secs(10))
        .await;
    let expected_path = dir.join("Documents").join("manual.pdf");
    assert_eq!(std::fs::read(&expected_path).unwrap(), *payload);

    let open_ack = send_req(
        &mut ws,
        2,
        MessageBody::OpenTaskFile {
            task_id: task_id.clone(),
        },
    )
    .await;
    assert!(matches!(open_ack.body, MessageBody::Ack { ok: true, .. }));

    let reveal_ack = send_req(
        &mut ws,
        3,
        MessageBody::RevealTaskInFolder {
            task_id: task_id.clone(),
        },
    )
    .await;
    assert!(matches!(reveal_ack.body, MessageBody::Ack { ok: true, .. }));

    let actions = platform.actions();
    assert!(actions.contains(&PlatformAction::OpenFile(expected_path.clone())));
    assert!(actions.contains(&PlatformAction::RevealInFolder(expected_path)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn update_task_properties_and_redownload_task_over_websocket() {
    let dir = temp_test_dir("t07_props");
    let token = "tok_t07_props";
    let store = TaskStore::open_in_memory().unwrap();
    let (addr, _mgr, _platform) = spawn_daemon_with_platform(dir.clone(), store.clone(), token).await;
    let payload = Arc::new(make_payload(72, 32 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 0, 0).await;

    let mut ws = connect_ws(addr, token).await;
    let dec = send_req(
        &mut ws,
        1,
        MessageBody::DownloadFile {
            url: url.clone(),
            filename: Some("report.zip".into()),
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

    // Update properties: referer, description, speed limit.
    let upd = send_req(
        &mut ws,
        2,
        MessageBody::UpdateTaskProperties {
            task_id: task_id.clone(),
            url: None,
            filename: Some("report-v2.zip".into()),
            save_dir: None,
            referer: Some("https://portal.example.com/files".into()),
            description: Some("Quarterly financial bundle".into()),
            headers: None,
            speed_limit_bps: Some(Some(128 * 1024)),
            expected_checksum: None,
            force_sync_without_validator: None,
            ignore_quota: None,
        },
    )
    .await;
    assert!(matches!(upd.body, MessageBody::Ack { ok: true, .. }));

    let mut seq = 3u64;
    let tasks = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].filename, "report-v2.zip");
    assert_eq!(
        tasks[0].referer.as_deref(),
        Some("https://portal.example.com/files")
    );
    assert_eq!(
        tasks[0].description.as_deref(),
        Some("Quarterly financial bundle")
    );
    assert_eq!(tasks[0].speed_limit_bps, Some(128 * 1024));
    assert!(tasks[0].created_at > 0, "created_at must be exposed in TaskStatusDto");

    let persisted = store.get_task(&task_id).unwrap().unwrap();
    assert_eq!(persisted.description.as_deref(), Some("Quarterly financial bundle"));
    assert_eq!(
        persisted.headers.get("Referer").map(String::as_str),
        Some("https://portal.example.com/files")
    );

    // Corrupt local output file and trigger RedownloadTask -> replaces file with fresh download.
    let renamed_path = PathBuf::from(&tasks[0].output_path);
    std::fs::write(&renamed_path, b"corrupted").unwrap();

    seq += 1;
    let redl = send_req(
        &mut ws,
        seq,
        MessageBody::RedownloadTask {
            task_id: task_id.clone(),
        },
    )
    .await;
    assert!(matches!(redl.body, MessageBody::Ack { ok: true, .. }));

    wait_for_tasks_completed(&mut ws, std::slice::from_ref(&task_id), Duration::from_secs(10))
        .await;
    assert_eq!(std::fs::read(&renamed_path).unwrap(), *payload);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn move_task_across_category_and_queue_and_delete_with_local_file() {
    let dir = temp_test_dir("t07_move");
    let token = "tok_t07_move";
    let store = TaskStore::open_in_memory().unwrap();
    store
        .upsert_queue(&StoredQueue {
            queue_id: "night".into(),
            name: "Night Sync Queue".into(),
            queue_type: adm_ipc::QueueType::Sync,
            max_concurrent: 2,
            running: false,
            sync_interval_mins: adm_ipc::DEFAULT_SYNC_INTERVAL_MINS,
            retry_interval_secs: adm_ipc::DEFAULT_RETRY_INTERVAL_SECS,
            max_retries: adm_ipc::DEFAULT_MAX_RETRIES,
            schedule: Default::default(),
            completion_action: Default::default(),
            completion_command: None,
            force_shutdown: false,
            created_at: 0,
            updated_at: 0,
        })
        .unwrap();

    let (addr, _mgr, _platform) = spawn_daemon_with_platform(dir.clone(), store, token).await;
    let payload = Arc::new(make_payload(73, 20 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 0, 0).await;

    let mut ws = connect_ws(addr, token).await;
    let mut create = async |seq: u64, name: &str| {
        let dec = send_req(
            &mut ws,
            seq,
            MessageBody::DownloadFile {
                url: format!("{url}?name={name}"),
                filename: Some(name.into()),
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
        match dec.body {
            MessageBody::DownloadDecision {
                task_id: Some(id), ..
            } => id,
            other => panic!("expected task_id, got {other:?}"),
        }
    };

    let t1 = create(1, "keep_file.bin").await;
    let t2 = create(2, "remove_file.bin").await;
    wait_for_tasks_completed(&mut ws, &[t1.clone(), t2.clone()], Duration::from_secs(10)).await;

    // Move t1 to category "Documents" and queue "night".
    let mv = send_req(
        &mut ws,
        3,
        MessageBody::MoveTask {
            task_id: t1.clone(),
            category: Some("Documents".into()),
            queue_id: Some("night".into()),
        },
    )
    .await;
    assert!(matches!(mv.body, MessageBody::Ack { ok: true, .. }));

    let mut seq = 4u64;
    let tasks = list_tasks(&mut ws, &mut seq).await;
    let moved_t1 = tasks.iter().find(|t| t.task_id == t1).unwrap();
    assert_eq!(moved_t1.category, "Documents");
    assert_eq!(moved_t1.queue_id, "night");
    let moved_path = PathBuf::from(&moved_t1.output_path);
    assert_eq!(moved_path, dir.join("Documents").join("keep_file.bin"));
    assert_eq!(std::fs::read(&moved_path).unwrap(), *payload);

    let t2_path = PathBuf::from(&tasks.iter().find(|t| t.task_id == t2).unwrap().output_path);
    assert!(t2_path.exists());

    // Delete t1 record only (file preserved on disk); delete t2 with delete_file=true (file deleted).
    seq += 1;
    let del1 = send_req(
        &mut ws,
        seq,
        MessageBody::DeleteTask {
            task_id: t1,
            delete_file: false,
        },
    )
    .await;
    assert!(matches!(del1.body, MessageBody::Ack { ok: true, .. }));
    assert!(moved_path.exists(), "delete_file=false must preserve disk file");

    seq += 1;
    let del2 = send_req(
        &mut ws,
        seq,
        MessageBody::DeleteTask {
            task_id: t2,
            delete_file: true,
        },
    )
    .await;
    assert!(matches!(del2.body, MessageBody::Ack { ok: true, .. }));
    assert!(!t2_path.exists(), "delete_file=true must remove disk file");

    let _ = std::fs::remove_dir_all(&dir);
}
