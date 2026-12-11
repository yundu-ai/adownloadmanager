mod common;

use adm_daemon::{run_ws_server_on_listener, DownloadManager, FakeClock};
use adm_ipc::{
    BatchDownloadItem, Envelope, MessageBody, QueueCompletionAction, QueueScheduleDto,
    MAIN_QUEUE_ID,
};
use adm_platform::{FakeOsPlatform, PlatformAction, PowerAction};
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
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn spawn_daemon_with_clock_and_platform(
    download_dir: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager, Arc<FakeClock>, Arc<FakeOsPlatform>) {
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
    let clock = Arc::new(FakeClock::new(0, 12, 0, 100)); // Monday 12:00
    mgr.set_clock(clock.clone());
    mgr.set_power_countdown_secs(1);
    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });
    (addr, mgr, clock, platform)
}

#[tokio::test]
async fn custom_queue_crud_reordering_and_scheduled_start_stop_windows() {
    let dir = temp_test_dir("t17_sched");
    let token = "tok_t17_sched";
    let (addr, mgr, clock, _platform) = spawn_daemon_with_clock_and_platform(dir.clone(), token).await;
    // Slight delay so stop-window can catch a running task mid-download.
    let payload = Arc::new(make_payload(171, 64 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 45, 4).await;

    let mut ws = connect_ws(addr, token).await;

    // 1. Create custom queue "Night Batch" with max_concurrent = 1 and stop it initially.
    let created = send_req(
        &mut ws,
        1,
        MessageBody::CreateQueue {
            name: "Night Batch".into(),
            max_concurrent: Some(1),
            queue_type: Default::default(),
            sync_interval_mins: None,
        },
    )
    .await;
    let MessageBody::QueueList { queues } = created.body else {
        panic!("expected QueueList");
    };
    let custom_q = queues.iter().find(|q| q.name == "Night Batch").unwrap();
    let qid = custom_q.queue_id.clone();
    assert_ne!(qid, MAIN_QUEUE_ID);

    let _ = send_req(&mut ws, 2, MessageBody::StopQueue { queue_id: qid.clone() }).await;

    // 2. Enqueue 3 tasks into stopped custom queue and reorder them to [t3, t1, t2].
    let batch = send_req(
        &mut ws,
        3,
        MessageBody::BatchDownloadFiles {
            items: vec![
                BatchDownloadItem {
                    url: url.clone(),
                    filename: Some("first.bin".into()),
                    referer: None,
                    cookies: None,
                    user_agent: None,
                    username: None,
                    password: None,
                    description: None,
                    headers: HashMap::new(),
                },
                BatchDownloadItem {
                    url: url.clone(),
                    filename: Some("second.bin".into()),
                    referer: None,
                    cookies: None,
                    user_agent: None,
                    username: None,
                    password: None,
                    description: None,
                    headers: HashMap::new(),
                },
                BatchDownloadItem {
                    url: url.clone(),
                    filename: Some("third.bin".into()),
                    referer: None,
                    cookies: None,
                    user_agent: None,
                    username: None,
                    password: None,
                    description: None,
                    headers: HashMap::new(),
                },
            ],
            queue_id: Some(qid.clone()),
            category: None,
        },
    )
    .await;
    let MessageBody::BatchDownloadResult { task_ids, .. } = batch.body else {
        panic!("expected BatchDownloadResult");
    };
    let (t1, t2, t3) = (task_ids[0].clone(), task_ids[1].clone(), task_ids[2].clone());

    let reorder = send_req(
        &mut ws,
        4,
        MessageBody::ReorderQueueTasks {
            queue_id: qid.clone(),
            task_ids: vec![t3.clone(), t1.clone(), t2.clone()],
        },
    )
    .await;
    assert!(matches!(reorder.body, MessageBody::Ack { ok: true, .. }));

    // 3. Configure one-shot weekday schedule: Mon-Fri 23:00 start, 06:00 stop.
    let weekday_mask: u8 = 0b001_1111; // Mon(0)..Fri(4)
    let _ = send_req(
        &mut ws,
        5,
        MessageBody::ConfigureQueue {
            queue_id: qid.clone(),
            name: Some("Night Ops".into()),
            queue_type: None,
            max_concurrent: Some(1),
            sync_interval_mins: None,
            retry_interval_secs: None,
            max_retries: None,
            schedule: Some(QueueScheduleDto {
                start_enabled: true,
                start_time: "23:00".into(),
                stop_enabled: true,
                stop_time: "06:00".into(),
                recurring: false,
                days_mask: weekday_mask,
                ..QueueScheduleDto::default()
            }),
            completion_action: None,
            completion_command: None,
            force_shutdown: None,
        },
    )
    .await;

    // Saturday 23:00 must NOT start the Mon-Fri queue!
    clock.set(5, 23, 0, 200);
    mgr.tick_queue_schedules().await;
    let mut seq = 6u64;
    let before = list_tasks(&mut ws, &mut seq).await;
    assert!(before.iter().all(|t| t.status == "queued"));

    // Monday 23:00 starts queue automatically; because max_concurrent=1 and order=[t3, t1, t2], t3 starts first!
    clock.set(0, 23, 0, 201);
    mgr.tick_queue_schedules().await;
    sleep(Duration::from_millis(60)).await;

    let during = list_tasks(&mut ws, &mut seq).await;
    let st3 = &during.iter().find(|t| t.task_id == t3).unwrap().status;
    assert!(
        st3 == "downloading" || st3 == "completed",
        "reordered first task t3 should run first, got {st3}"
    );

    // Wait for all 3 to complete and verify finish order: t3 <= t1 <= t2!
    let times = wait_for_tasks_completed(
        &mut ws,
        &[t1.clone(), t2.clone(), t3.clone()],
        Duration::from_secs(15),
    )
    .await;
    assert!(times[&t3] <= times[&t1]);
    assert!(times[&t1] <= times[&t2]);

    // Tuesday 06:00 triggers scheduled stop!
    clock.set(1, 6, 0, 300);
    mgr.tick_queue_schedules().await;
    seq += 1;
    let ql = send_req(&mut ws, seq, MessageBody::ListQueues).await;
    let MessageBody::QueueList { queues } = ql.body else {
        panic!("expected QueueList");
    };
    let q_now = queues.iter().find(|q| q.queue_id == qid).unwrap();
    assert!(!q_now.running, "scheduled stop should set queue.running = false");
    assert!(
        !q_now.schedule.start_enabled && !q_now.schedule.stop_enabled,
        "one-shot schedule flags must auto-disable after firing"
    );

    // Deleting custom queue migrates its tasks safely back to main queue.
    seq += 1;
    let del = send_req(&mut ws, seq, MessageBody::DeleteQueue { queue_id: qid }).await;
    assert!(matches!(del.body, MessageBody::QueueList { .. }));
    let migrated = list_tasks(&mut ws, &mut seq).await;
    assert!(migrated.iter().all(|t| t.queue_id == MAIN_QUEUE_ID));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn queue_completion_triggers_cancellable_countdown_and_executes_power_actions() {
    let dir = temp_test_dir("t17_power");
    let token = "tok_t17_power";
    let (addr, mgr, _clock, platform) =
        spawn_daemon_with_clock_and_platform(dir.clone(), token).await;
    let payload = Arc::new(make_payload(172, 16 * 1024));
    let url = spawn_mock_range_server(payload, 0, 0).await;

    let mut ws = connect_ws(addr, token).await;

    // 1. Configure Shutdown action with 3s countdown -> cancel it before expiry -> ZERO power actions!
    mgr.set_power_countdown_secs(3);
    let _ = send_req(
        &mut ws,
        1,
        MessageBody::ConfigureQueue {
            queue_id: MAIN_QUEUE_ID.into(),
            name: None,
            queue_type: None,
            max_concurrent: None,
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
            url: url.clone(),
            filename: Some("cancel_power.bin".into()),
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

    let cancel_ack = send_req(
        &mut ws,
        3,
        MessageBody::CancelPowerAction { countdown_id },
    )
    .await;
    assert!(matches!(cancel_ack.body, MessageBody::Ack { ok: true, .. }));
    sleep(Duration::from_millis(1200)).await;
    assert!(
        !platform
            .actions()
            .iter()
            .any(|a| matches!(a, PlatformAction::Power(_))),
        "cancelled countdown must not execute power action"
    );

    // 2. Test Sleep, ExitApp, and Shutdown executing through OsPlatform Fake when not cancelled.
    mgr.set_power_countdown_secs(0);
    let mut seq = 10u64;
    for (idx, (q_act, expected_p)) in [
        (QueueCompletionAction::Sleep, PowerAction::Sleep),
        (QueueCompletionAction::ExitApp, PowerAction::ExitApp),
        (QueueCompletionAction::Shutdown, PowerAction::Shutdown),
    ]
    .into_iter()
    .enumerate()
    {
        seq += 1;
        let _ = send_req(
            &mut ws,
            seq,
            MessageBody::ConfigureQueue {
                queue_id: MAIN_QUEUE_ID.into(),
                name: None,
                queue_type: None,
                max_concurrent: None,
                sync_interval_mins: None,
                retry_interval_secs: None,
                max_retries: None,
                schedule: None,
                completion_action: Some(q_act),
                completion_command: None,
                force_shutdown: None,
            },
        )
        .await;
        seq += 1;
        let dec = send_req(
            &mut ws,
            seq,
            MessageBody::DownloadFile {
                url: format!("{url}?power={idx}"),
                filename: Some(format!("power_{idx}.bin")),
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
            task_id: Some(tid), ..
        } = dec.body
        else {
            panic!("expected task_id");
        };
        wait_for_tasks_completed(&mut ws, &[tid], Duration::from_secs(10)).await;
        sleep(Duration::from_millis(120)).await;
        assert!(
            platform
                .actions()
                .contains(&PlatformAction::Power(expected_p)),
            "expected {expected_p:?} in {:?}",
            platform.actions()
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
