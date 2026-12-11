mod common;

use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{Envelope, MessageBody, TaskCompletionAction};
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use common::{
    connect_ws, list_tasks, make_payload, send_req, spawn_mock_range_server, temp_test_dir,
    wait_for_tasks_completed,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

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
async fn task_progress_events_include_per_connection_details_and_live_speed_control() {
    let dir = temp_test_dir("t08_details");
    let token = "tok_t08_details";
    let (addr, _mgr, _platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    // 1.5 MiB payload with slight delay on initial chunks so multiple segments & progress ticks emit.
    let payload = Arc::new(make_payload(81, 1536 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 40, 12).await;

    let mut ws = connect_ws(addr, token).await;
    let dec = send_req(
        &mut ws,
        1,
        MessageBody::DownloadFile {
            url,
            filename: Some("big_pack.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(4),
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

    // Wait for a live TaskProgress event containing detailed segment progress & speed snapshot.
    let mut saw_detail = false;
    let mut adjusted_limit = false;
    let mut completed = false;
    timeout(Duration::from_secs(15), async {
        while !completed {
            let Some(Ok(Message::Text(txt))) = ws.next().await else {
                panic!("WS closed before completion");
            };
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id: tid,
                status,
                segments,
                ..
            } = env.body
            {
                if tid != task_id {
                    continue;
                }
                if segments.iter().any(|sg| {
                    sg.downloaded_bytes > 0
                        && !sg.detail_state.is_empty()
                        && (sg.detail_state == "receiving" || sg.detail_state == "completed")
                }) {
                    saw_detail = true;
                }
                if !adjusted_limit && status == "downloading" && !segments.is_empty() {
                    adjusted_limit = true;
                    // Dynamically set per-task speed limit (512 KiB/s) while downloading.
                    let ack = send_req(
                        &mut ws,
                        2,
                        MessageBody::SetTaskSpeedLimit {
                            task_id: task_id.clone(),
                            rate_bps: Some(512 * 1024),
                        },
                    )
                    .await;
                    assert!(matches!(ack.body, MessageBody::Ack { ok: true, .. }));
                }
                if status == "completed" {
                    completed = true;
                }
            }
        }
    })
    .await
    .expect("timed out waiting for detailed progress & completion");

    assert!(
        saw_detail,
        "TaskProgress events must include per-segment downloaded_bytes and detail_state"
    );

    let mut seq = 10u64;
    let tasks = list_tasks(&mut ws, &mut seq).await;
    let t = tasks.iter().find(|t| t.task_id == task_id).unwrap();
    assert_eq!(t.speed_limit_bps, Some(512 * 1024));
    assert_eq!(
        std::fs::read(dir.join("General").join("big_pack.bin")).unwrap(),
        *payload
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn task_completion_action_open_file_and_reveal_in_folder_invoke_os_platform() {
    let dir = temp_test_dir("t08_complete_action");
    let token = "tok_t08_action";
    let (addr, _mgr, platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(82, 96 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 50, 4).await;

    let mut ws = connect_ws(addr, token).await;

    // Task 1: OpenFile upon completion.
    let dec1 = send_req(
        &mut ws,
        1,
        MessageBody::DownloadFile {
            url: format!("{url}?act=open"),
            filename: Some("auto_open.pdf".into()),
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
        task_id: Some(t1), ..
    } = dec1.body
    else {
        panic!("expected t1");
    };
    let set1 = send_req(
        &mut ws,
        2,
        MessageBody::SetTaskCompletionAction {
            task_id: t1.clone(),
            action: TaskCompletionAction::OpenFile,
        },
    )
    .await;
    assert!(matches!(set1.body, MessageBody::Ack { ok: true, .. }));

    // Task 2: RevealInFolder upon completion.
    let dec2 = send_req(
        &mut ws,
        3,
        MessageBody::DownloadFile {
            url: format!("{url}?act=reveal"),
            filename: Some("auto_reveal.zip".into()),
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
        task_id: Some(t2), ..
    } = dec2.body
    else {
        panic!("expected t2");
    };
    let set2 = send_req(
        &mut ws,
        4,
        MessageBody::SetTaskCompletionAction {
            task_id: t2.clone(),
            action: TaskCompletionAction::RevealInFolder,
        },
    )
    .await;
    assert!(matches!(set2.body, MessageBody::Ack { ok: true, .. }));

    wait_for_tasks_completed(&mut ws, &[t1, t2], Duration::from_secs(12)).await;
    // Allow brief moment for post-completion platform action dispatch.
    tokio::time::sleep(Duration::from_millis(80)).await;

    let actions = platform.actions();
    let expected_open = dir.join("Documents").join("auto_open.pdf");
    let expected_reveal = dir.join("Compressed").join("auto_reveal.zip");
    assert!(
        actions.contains(&PlatformAction::OpenFile(expected_open)),
        "expected OpenFile action, got {actions:?}"
    );
    assert!(
        actions.contains(&PlatformAction::RevealInFolder(expected_reveal)),
        "expected RevealInFolder action, got {actions:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
