use crate::common;
use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{
    Envelope, ManualProxySpec, MessageBody, PerProtocolProxies, QueueCompletionAction,
    TaskCompletionAction, MAIN_QUEUE_ID, REDACTED_SECRET,
};
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use crate::common::{
    connect_ws, list_tasks, make_payload, send_req, spawn_mock_range_server,
    spawn_static_media_server, temp_test_dir,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};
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
async fn queue_with_completed_and_failed_task_does_not_trigger_power_action() {
    let dir = temp_test_dir("t01_no_power_on_fail");
    let token = "tok_t01_no_power";
    let (addr, mgr, platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    mgr.set_power_countdown_secs(1);

    let mut routes = HashMap::new();
    routes.insert("/ok.bin".into(), make_payload(11, 16 * 1024));
    let base_url = spawn_static_media_server(routes).await;

    let mut ws = connect_ws(addr, token).await;

    let _ = send_req(
        &mut ws,
        1,
        MessageBody::ConfigureQueue {
            queue_id: MAIN_QUEUE_ID.into(),
            name: None,
            queue_type: None,
            max_concurrent: Some(2),
            sync_interval_mins: None,
            retry_interval_secs: None,
            max_retries: None,
            schedule: None,
            completion_action: Some(QueueCompletionAction::Shutdown),
            completion_command: None,
            force_shutdown: None,
        },
    )
    .await;

    // Submit failing task first and wait for it to enter `failed: ...` state.
    let fail_dec = send_req(
        &mut ws,
        2,
        MessageBody::DownloadFile {
            url: format!("{base_url}/missing.bin"),
            filename: Some("missing.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(1),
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
        task_id: Some(fail_tid),
        ..
    } = fail_dec.body
    else {
        panic!("expected fail task_id");
    };

    timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::TaskProgress {
                task_id, status, ..
            } = env.body
            {
                if task_id == fail_tid && status.starts_with("failed") {
                    break;
                }
            }
        }
    })
    .await
    .expect("missing.bin should fail");

    // Now submit a succeeding task into the same queue.
    let ok_dec = send_req(
        &mut ws,
        3,
        MessageBody::DownloadFile {
            url: format!("{base_url}/ok.bin"),
            filename: Some("ok.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(1),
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
        task_id: Some(ok_tid),
        ..
    } = ok_dec.body
    else {
        panic!("expected ok task_id");
    };

    let mut saw_countdown = false;
    let mut ok_done = false;
    let _ = timeout(Duration::from_millis(1400), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            match env.body {
                MessageBody::TaskProgress {
                    task_id, status, ..
                } if task_id == ok_tid && status.starts_with("completed") => {
                    ok_done = true;
                }
                MessageBody::PowerActionCountdown { .. } => {
                    saw_countdown = true;
                    break;
                }
                _ => {}
            }
        }
    })
    .await;

    assert!(ok_done, "ok.bin must have completed");
    assert!(
        !saw_countdown,
        "queue containing a failed task must NOT trigger PowerActionCountdown"
    );

    let mut seq = 10u64;
    let tasks = list_tasks(&mut ws, &mut seq).await;
    assert!(tasks
        .iter()
        .any(|t| t.task_id == fail_tid && t.status.starts_with("failed")));
    assert!(
        !platform
            .actions()
            .iter()
            .any(|a| matches!(a, PlatformAction::Power(_))),
        "queue with failed task must NOT execute any power action, got {:?}",
        platform.actions()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn manual_stop_queue_cancels_active_power_action_countdown() {
    let dir = temp_test_dir("t01_stop_cancels_power");
    let token = "tok_t01_stop_power";
    let (addr, mgr, platform) = spawn_daemon_with_platform(dir.clone(), token).await;
    mgr.set_power_countdown_secs(3);

    let payload = Arc::new(make_payload(12, 16 * 1024));
    let url = spawn_mock_range_server(payload, 0, 0).await;

    let mut ws = connect_ws(addr, token).await;

    let _ = send_req(
        &mut ws,
        1,
        MessageBody::ConfigureQueue {
            queue_id: MAIN_QUEUE_ID.into(),
            name: None,
            queue_type: None,
            max_concurrent: Some(1),
            sync_interval_mins: None,
            retry_interval_secs: None,
            max_retries: None,
            schedule: None,
            completion_action: Some(QueueCompletionAction::Shutdown),
            completion_command: None,
            force_shutdown: None,
        },
    )
    .await;

    let _ = send_req(
        &mut ws,
        2,
        MessageBody::DownloadFile {
            url,
            filename: Some("done.bin".into()),
            headers: HashMap::new(),
            max_connections: Some(1),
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

    let countdown_id = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::PowerActionCountdown {
                countdown_id,
                action: QueueCompletionAction::Shutdown,
                ..
            } = env.body
            {
                return countdown_id;
            }
        }
        panic!("WS closed before PowerActionCountdown");
    })
    .await
    .expect("timed out waiting for PowerActionCountdown");

    // Manually stop the queue -> must cancel the running power action countdown and broadcast PowerActionCancelled!
    let mut observer = connect_ws(addr, token).await;
    let stop_reply = send_req(
        &mut ws,
        3,
        MessageBody::StopQueue {
            queue_id: MAIN_QUEUE_ID.into(),
        },
    )
    .await;
    assert!(matches!(stop_reply.body, MessageBody::QueueList { .. }));

    let cancelled_id = timeout(Duration::from_secs(3), async {
        while let Some(Ok(Message::Text(txt))) = observer.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::PowerActionCancelled { countdown_id } = env.body {
                return countdown_id;
            }
        }
        panic!("WS closed before PowerActionCancelled");
    })
    .await
    .expect("StopQueue must broadcast PowerActionCancelled");
    assert_eq!(cancelled_id, countdown_id);

    // Wait past the original 3s countdown to verify no power action fires.
    sleep(Duration::from_millis(3300)).await;
    assert!(
        !platform
            .actions()
            .iter()
            .any(|a| matches!(a, PlatformAction::Power(_))),
        "manual StopQueue must cancel pending power countdown {countdown_id}, got {:?}",
        platform.actions()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn task_completion_action_persists_across_daemon_restart_and_redacts_secrets() {
    let dir = temp_test_dir("t01_persist_restart");
    let db_path = dir.join("adm.db");
    let token = "tok_t01_persist";
    let payload = Arc::new(make_payload(19, 8 * 1024));
    let url = spawn_mock_range_server(payload, 0, 0).await;

    let task_id = {
        let store = TaskStore::open(&db_path).unwrap();
        let (addr, mgr) = common::spawn_daemon_with_store(dir.clone(), store, token).await;
        let mut ws = connect_ws(addr, token).await;

        // Pause main queue so the task stays queued while we configure its completion_action.
        let _ = send_req(
            &mut ws,
            1,
            MessageBody::StopQueue {
                queue_id: MAIN_QUEUE_ID.into(),
            },
        )
        .await;

        let dec = send_req(
            &mut ws,
            2,
            MessageBody::DownloadFile {
                url: url.clone(),
                filename: Some("persist.bin".into()),
                headers: HashMap::from([
                    ("Authorization".into(), "Bearer super-secret-jwt".into()),
                    ("Cookie".into(), "sid=top-secret".into()),
                    ("Referer".into(), "https://origin.example/page".into()),
                    ("X-Custom".into(), "visible-val".into()),
                ]),
                max_connections: Some(1),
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
            task_id: Some(tid), ..
        } = dec.body
        else {
            panic!("expected task_id");
        };

        let ack = send_req(
            &mut ws,
            3,
            MessageBody::SetTaskCompletionAction {
                task_id: tid.clone(),
                action: TaskCompletionAction::RevealInFolder,
            },
        )
        .await;
        assert!(matches!(ack.body, MessageBody::Ack { ok: true, .. }));

        // Also verify per-protocol proxy passwords are redacted over IPC and preserved on roundtrip.
        let MessageBody::SettingsSnapshot { mut settings, .. } =
            send_req(&mut ws, 4, MessageBody::GetSettings).await.body
        else {
            panic!("expected SettingsSnapshot");
        };
        settings.per_protocol_proxies = PerProtocolProxies {
            http: Some(ManualProxySpec {
                scheme: "http".into(),
                host: "127.0.0.1".into(),
                port: "8080".into(),
                username: "alice".into(),
                password: "raw-http-proxy-password".into(),
            }),
            ..PerProtocolProxies::default()
        };
        let upd = send_req(&mut ws, 5, MessageBody::UpdateSettings { settings }).await;
        let MessageBody::SettingsUpdated {
            settings: redacted_back,
            ..
        } = upd.body
        else {
            panic!("expected SettingsUpdated");
        };
        assert_eq!(
            redacted_back
                .per_protocol_proxies
                .http
                .as_ref()
                .unwrap()
                .password,
            REDACTED_SECRET
        );
        // Echoing back the redacted settings must keep the real stored password intact.
        let _ = send_req(
            &mut ws,
            6,
            MessageBody::UpdateSettings {
                settings: redacted_back,
            },
        )
        .await;
        assert_eq!(
            mgr.settings()
                .await
                .per_protocol_proxies
                .http
                .as_ref()
                .unwrap()
                .password,
            "raw-http-proxy-password"
        );

        tid
    };

    // Simulate full daemon restart: reopen SQLite file with a brand-new DownloadManager.
    let reopened_store = TaskStore::open(&db_path).unwrap();
    let (addr2, mgr2) = common::spawn_daemon_with_store(dir.clone(), reopened_store, token).await;
    let mut ws2 = connect_ws(addr2, token).await;
    let mut seq = 10u64;
    let tasks = list_tasks(&mut ws2, &mut seq).await;
    let reloaded = tasks
        .iter()
        .find(|t| t.task_id == task_id)
        .expect("task must reload after daemon restart");

    assert_eq!(
        reloaded.completion_action,
        TaskCompletionAction::RevealInFolder,
        "completion_action must persist across daemon restarts"
    );
    assert_eq!(
        reloaded.headers.get("X-Custom").map(String::as_str),
        Some("visible-val")
    );
    assert_eq!(
        reloaded.headers.get("Referer").map(String::as_str),
        Some("https://origin.example/page")
    );
    assert!(!reloaded.headers.contains_key("Authorization"));
    assert!(!reloaded.headers.contains_key("Cookie"));

    assert_eq!(
        mgr2.settings()
            .await
            .per_protocol_proxies
            .http
            .as_ref()
            .unwrap()
            .password,
        "raw-http-proxy-password"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
