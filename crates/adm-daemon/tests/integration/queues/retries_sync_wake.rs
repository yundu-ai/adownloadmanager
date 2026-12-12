use crate::common;
use adm_daemon::Clock;
use adm_ipc::{Envelope, MessageBody, QueueCompletionAction, QueueScheduleDto, QueueType};
use adm_platform::{days_from_civil, PowerAction};
use adm_store::TaskStore;
use crate::common::{
    batch_enqueue_ws, batch_item, configure_queue_ws, connect_ws, create_queue_ws, list_tasks,
    make_payload, send_req, spawn_daemon_with_clock_and_platform, spawn_mock_range_server,
    spawn_retry_mock_server, spawn_sync_mock_server, temp_test_dir, wait_for_tasks_completed,
    RetryMockState, SyncRoute,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn wait_for_failed(
    ws: &mut common::WsClient,
    seq: &mut u64,
    task_id: &str,
    expected_retries: u32,
    max_wait: Duration,
) {
    timeout(max_wait, async {
        loop {
            let cur = list_tasks(ws, seq).await;
            let t = cur.iter().find(|t| t.task_id == task_id).unwrap();
            if t.status.starts_with("failed") {
                assert_eq!(t.retry_count, expected_retries);
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("timed out waiting for failed status");
}

#[tokio::test]
async fn download_queue_retries_retryable_at_tail_and_stops_on_permanent_or_max() {
    let dir = temp_test_dir("v2_07_retry");
    let token = "tok_v2_07_retry";
    let store = TaskStore::open_in_memory().unwrap();
    let (addr, _mgr, _clock, _platform) =
        spawn_daemon_with_clock_and_platform(dir.clone(), store.clone(), token).await;
    let payload = Arc::new(make_payload(77, 8 * 1024));
    let state = RetryMockState::default();
    let base = spawn_retry_mock_server(state.clone(), payload.clone()).await;

    let mut ws = connect_ws(addr, token).await;
    let mut seq = 0u64;

    let qid = create_queue_ws(&mut ws, &mut seq, "Retry Queue", QueueType::Download, 1, None).await;
    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::StopQueue { queue_id: qid.clone() }).await;
    configure_queue_ws(&mut ws, &mut seq, &qid, Some(1), Some(2), None, None, None, None).await;

    let ids = batch_enqueue_ws(
        &mut ws,
        &mut seq,
        vec![
            batch_item(format!("{base}/flaky.bin"), "flaky.bin"),
            batch_item(format!("{base}/fast.bin"), "fast.bin"),
        ],
        Some(qid.clone()),
    )
    .await;
    let (flaky_id, fast_id) = (ids[0].clone(), ids[1].clone());

    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::StartQueue { queue_id: qid.clone() }).await;

    let done = wait_for_tasks_completed(
        &mut ws,
        &[flaky_id.clone(), fast_id.clone()],
        Duration::from_secs(8),
    )
    .await;
    assert!(
        done[&fast_id] < done[&flaky_id],
        "fast task must run immediately while flaky waits backoff"
    );

    let tasks = list_tasks(&mut ws, &mut seq).await;
    let flaky_t = tasks.iter().find(|t| t.task_id == flaky_id).unwrap();
    let fast_t = tasks.iter().find(|t| t.task_id == fast_id).unwrap();
    assert_eq!(flaky_t.retry_count, 1);
    assert!(flaky_t.last_attempt_at.is_some());
    assert!(flaky_t.queue_order > fast_t.queue_order, "failed task must move to queue tail");
    assert_eq!(std::fs::read(&flaky_t.output_path).unwrap(), *payload);
    assert_eq!(store.get_task(&flaky_id).unwrap().unwrap().retry_count, 1);

    // Permanent 404 fails immediately without retry.
    let id404 = batch_enqueue_ws(
        &mut ws,
        &mut seq,
        vec![batch_item(format!("{base}/gone404.bin"), "gone404.bin")],
        Some(qid.clone()),
    )
    .await
    .remove(0);
    wait_for_failed(&mut ws, &mut seq, &id404, 0, Duration::from_secs(4)).await;
    assert_eq!(state.gone_hits.load(Ordering::SeqCst), 1);

    // Retryable 500 stops after 1 initial + 2 retries = 3 hits.
    let id500 = batch_enqueue_ws(
        &mut ws,
        &mut seq,
        vec![batch_item(format!("{base}/always500.bin"), "always500.bin")],
        Some(qid.clone()),
    )
    .await
    .remove(0);
    wait_for_failed(&mut ws, &mut seq, &id500, 2, Duration::from_secs(8)).await;
    assert_eq!(state.always500_hits.load(Ordering::SeqCst), 3);

    // max_retries = 0 disables retry even on HTTP 429.
    configure_queue_ws(&mut ws, &mut seq, &qid, None, Some(0), None, None, None, None).await;
    let id429 = batch_enqueue_ws(
        &mut ws,
        &mut seq,
        vec![batch_item(format!("{base}/rate429.bin"), "rate429.bin")],
        Some(qid),
    )
    .await
    .remove(0);
    wait_for_failed(&mut ws, &mut seq, &id429, 0, Duration::from_secs(4)).await;
    assert_eq!(state.rate429_hits.load(Ordering::SeqCst), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn sync_queue_accepts_completed_detects_updates_and_handles_missing_validators() {
    let dir = temp_test_dir("v2_07_sync");
    let token = "tok_v2_07_sync";
    let store = TaskStore::open_in_memory().unwrap();
    let (addr, mgr, clock, _platform) =
        spawn_daemon_with_clock_and_platform(dir.clone(), store, token).await;

    let routes = Arc::new(Mutex::new(HashMap::from([
        (
            "/doc.bin".into(),
            SyncRoute {
                body: b"version-1-payload-bytes".to_vec(),
                etag: Some("\"doc-v1\"".into()),
                last_modified: Some("Wed, 01 Jan 2025 00:00:00 GMT".into()),
                omit_content_length: false,
                get_hits: 0,
                head_hits: 0,
            },
        ),
        (
            "/noval.bin".into(),
            SyncRoute {
                body: b"noval-v1".to_vec(),
                etag: None,
                last_modified: None,
                omit_content_length: true,
                get_hits: 0,
                head_hits: 0,
            },
        ),
    ])));
    let base = spawn_sync_mock_server(routes.clone()).await;

    let mut ws = connect_ws(addr, token).await;
    let mut seq = 0u64;

    let sync_qid = create_queue_ws(&mut ws, &mut seq, "Docs Sync", QueueType::Sync, 2, Some(10)).await;
    let dl_qid = create_queue_ws(&mut ws, &mut seq, "Other Download", QueueType::Download, 2, None).await;

    let ids = batch_enqueue_ws(
        &mut ws,
        &mut seq,
        vec![
            batch_item(format!("{base}/doc.bin"), "doc.bin"),
            batch_item(format!("{base}/noval.bin"), "noval.bin"),
        ],
        None,
    )
    .await;
    let (doc_id, noval_id) = (ids[0].clone(), ids[1].clone());
    wait_for_tasks_completed(&mut ws, &[doc_id.clone(), noval_id.clone()], Duration::from_secs(5)).await;

    // Domain rule: completed task rejected from Download Queue, accepted into Sync Queue.
    seq += 1;
    let bad_move = send_req(
        &mut ws,
        seq,
        MessageBody::MoveTask {
            task_id: doc_id.clone(),
            category: None,
            queue_id: Some(dl_qid),
        },
    )
    .await;
    assert!(matches!(bad_move.body, MessageBody::Error { .. }));

    for tid in [&doc_id, &noval_id] {
        seq += 1;
        let ok_move = send_req(
            &mut ws,
            seq,
            MessageBody::MoveTask {
                task_id: tid.clone(),
                category: None,
                queue_id: Some(sync_qid.clone()),
            },
        )
        .await;
        assert!(matches!(ok_move.body, MessageBody::Ack { ok: true, .. }));
    }

    let doc_gets_before = routes.lock().unwrap().get("/doc.bin").unwrap().get_hits;
    let noval_gets_before = routes.lock().unwrap().get("/noval.bin").unwrap().get_hits;

    // StartQueue on Sync Queue runs immediate sync pass: doc unchanged, noval skipped with hint.
    let mut observer = connect_ws(addr, token).await;
    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::StartQueue { queue_id: sync_qid.clone() }).await;

    let mut saw_unchanged = false;
    let mut saw_no_val_skip = false;
    let _ = timeout(Duration::from_secs(2), async {
        while !(saw_unchanged && saw_no_val_skip) {
            if let Some(Ok(Message::Text(txt))) = observer.next().await {
                let env: Envelope = serde_json::from_str(&txt).unwrap();
                if let MessageBody::SyncQueueEvent { task_id, outcome, .. } = env.body {
                    if task_id == doc_id && outcome == "unchanged" { saw_unchanged = true; }
                    if task_id == noval_id && outcome == "skipped_no_validator" { saw_no_val_skip = true; }
                }
            }
        }
    })
    .await;
    assert!(saw_unchanged, "doc.bin should report unchanged");
    assert!(saw_no_val_skip, "noval.bin should report skipped_no_validator");
    assert_eq!(routes.lock().unwrap().get("/doc.bin").unwrap().get_hits, doc_gets_before);
    assert_eq!(routes.lock().unwrap().get("/noval.bin").unwrap().get_hits, noval_gets_before);

    // Mutate remote doc.bin -> advance clock by sync_interval_mins -> periodic sync silently overwrites!
    {
        let mut map = routes.lock().unwrap();
        let doc = map.get_mut("/doc.bin").unwrap();
        doc.body = b"version-2-updated-content-here!".to_vec();
        doc.etag = Some("\"doc-v2\"".into());
    }
    let mut sync_ws = connect_ws(addr, token).await;
    let cur = clock.now();
    clock.set_date(cur.year, cur.month, cur.day, cur.weekday, cur.hour, cur.minute + 10, cur.minute_epoch + 10);
    mgr.tick_queue_schedules().await;

    wait_for_tasks_completed(&mut sync_ws, std::slice::from_ref(&doc_id), Duration::from_secs(5)).await;
    let tasks = list_tasks(&mut ws, &mut seq).await;
    let doc_t = tasks.iter().find(|t| t.task_id == doc_id).unwrap();
    assert_eq!(doc_t.queue_id, sync_qid, "task must stay in Sync Queue after sync");
    assert_eq!(doc_t.filename, "doc.bin", "silent overwrite must keep original filename");
    assert_eq!(std::fs::read(&doc_t.output_path).unwrap(), b"version-2-updated-content-here!");
    let dup_candidate = std::path::PathBuf::from(&doc_t.output_path)
        .parent()
        .unwrap()
        .join("doc (1).bin");
    assert!(!dup_candidate.exists(), "Sync Queue must overwrite silently instead of auto-renaming");
    let noval_desc = tasks.iter().find(|t| t.task_id == noval_id).unwrap().description.clone();
    assert!(noval_desc.as_deref().unwrap_or("").contains("no validator"));

    // Enable force_sync_without_validator on noval.bin -> TriggerSyncQueue forces silent overwrite!
    routes.lock().unwrap().get_mut("/noval.bin").unwrap().body = b"noval-v2-forced".to_vec();
    seq += 1;
    let upd = send_req(
        &mut ws,
        seq,
        MessageBody::UpdateTaskProperties {
            task_id: noval_id.clone(),
            url: None,
            filename: None,
            save_dir: None,
            referer: None,
            description: None,
            headers: None,
            speed_limit_bps: None,
            expected_checksum: None,
            force_sync_without_validator: Some(true),
            ignore_quota: None,
        },
    )
    .await;
    assert!(matches!(upd.body, MessageBody::Ack { ok: true, .. }));

    let mut force_ws = connect_ws(addr, token).await;
    seq += 1;
    let trig = send_req(&mut ws, seq, MessageBody::TriggerSyncQueue { queue_id: sync_qid.clone() }).await;
    assert!(matches!(trig.body, MessageBody::Ack { ok: true, .. }));
    wait_for_tasks_completed(&mut force_ws, std::slice::from_ref(&noval_id), Duration::from_secs(5)).await;

    let tasks = list_tasks(&mut ws, &mut seq).await;
    let noval_t = tasks.iter().find(|t| t.task_id == noval_id).unwrap();
    assert!(noval_t.force_sync_without_validator);
    assert_eq!(noval_t.queue_id, sync_qid);
    assert_eq!(std::fs::read(&noval_t.output_path).unwrap(), b"noval-v2-forced");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn startup_one_time_date_completion_script_force_shutdown_and_wake_timer() {
    let dir = temp_test_dir("v2_07_sched_wake");
    let db_path = dir.join("adm.db");
    let token = "tok_v2_07_sched";
    let payload = Arc::new(make_payload(88, 12 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 0, 0).await;

    let marker = dir.join("queue_done.marker");
    #[cfg(unix)]
    let completion_cmd = format!("touch \"{}\"", marker.display());
    #[cfg(windows)]
    let completion_cmd = format!(
        "powershell -NoProfile -Command \"Set-Content -Path '{}' -Value 'ok'\"",
        marker.display()
    );

    let (addr, mgr, clock, platform) = spawn_daemon_with_clock_and_platform(
        dir.clone(),
        TaskStore::open(&db_path).unwrap(),
        token,
    )
    .await;
    let mut ws = connect_ws(addr, token).await;
    let mut seq = 0u64;

    let qid = create_queue_ws(&mut ws, &mut seq, "Xmas Night", QueueType::Download, 1, None).await;
    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::StopQueue { queue_id: qid.clone() }).await;
    let gift_id = batch_enqueue_ws(
        &mut ws,
        &mut seq,
        vec![batch_item(url.clone(), "gift.bin")],
        Some(qid.clone()),
    )
    .await
    .remove(0);

    configure_queue_ws(
        &mut ws,
        &mut seq,
        &qid,
        None,
        None,
        Some(QueueScheduleDto {
            start_enabled: true,
            start_time: "03:30".into(),
            stop_enabled: false,
            stop_time: String::new(),
            recurring: false,
            days_mask: 0x7F,
            start_on_startup: false,
            one_time_date: Some("2026-12-25".into()),
            wake_from_sleep: true,
        }),
        Some(QueueCompletionAction::Shutdown),
        Some(completion_cmd),
        Some(true),
    )
    .await;

    // Wake timer must be armed on FakeOsPlatform for 2026-12-25 03:30.
    let expected_wake = days_from_civil(2026, 12, 25) * 86_400 + 3 * 3600 + 30 * 60;
    assert_eq!(platform.scheduled_wake_timers(), vec![expected_wake]);

    // Wrong date (2026-12-24 03:30) must NOT start queue.
    let d24 = days_from_civil(2026, 12, 24);
    clock.set_date(2026, 12, 24, 3, 3, 30, (d24 * 86_400 + 3 * 3600 + 30 * 60) / 60);
    mgr.tick_queue_schedules().await;
    let before = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(before.iter().find(|t| t.task_id == gift_id).unwrap().status, "queued");

    // Matching date (2026-12-25 03:30) starts queue, runs completion script, and records forced Shutdown.
    let d25 = days_from_civil(2026, 12, 25);
    clock.set_date(2026, 12, 25, 4, 3, 30, (d25 * 86_400 + 3 * 3600 + 30 * 60) / 60);
    mgr.tick_queue_schedules().await;
    wait_for_tasks_completed(&mut ws, &[gift_id], Duration::from_secs(6)).await;
    sleep(Duration::from_millis(250)).await;

    assert!(marker.exists(), "completion_command must run when queue finishes cleanly");
    assert!(
        platform.recorded_power_actions().contains(&(PowerAction::Shutdown, true)),
        "expected forced Shutdown on FakeOsPlatform, got {:?}",
        platform.recorded_power_actions()
    );
    assert!(
        platform.wake_timer_cancellations() >= 1,
        "one-time schedule firing and auto-disabling should cancel stale wake timer"
    );
    seq += 1;
    let q_after = send_req(&mut ws, seq, MessageBody::ListQueues).await;
    let MessageBody::QueueList { queues: qs_after } = q_after.body else { panic!(); };
    let xmas_q = qs_after.iter().find(|q| q.queue_id == qid).unwrap();
    assert!(!xmas_q.schedule.start_enabled, "one_time_date schedule must auto-disable once fired");

    // start_on_startup: reopen SQLite DB in a fresh DownloadManager and verify run_startup_queues() starts it.
    let boot_qid = create_queue_ws(&mut ws, &mut seq, "Boot Queue", QueueType::Download, 1, None).await;
    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::StopQueue { queue_id: boot_qid.clone() }).await;
    configure_queue_ws(
        &mut ws,
        &mut seq,
        &boot_qid,
        None,
        None,
        Some(QueueScheduleDto { start_on_startup: true, ..QueueScheduleDto::default() }),
        None,
        None,
        None,
    )
    .await;
    let boot_tid = batch_enqueue_ws(
        &mut ws,
        &mut seq,
        vec![batch_item(url, "startup.bin")],
        Some(boot_qid.clone()),
    )
    .await
    .remove(0);

    let (addr2, mgr2, _clk2, _plat2) = spawn_daemon_with_clock_and_platform(
        dir.clone(),
        TaskStore::open(&db_path).unwrap(),
        token,
    )
    .await;
    let mut ws2 = connect_ws(addr2, token).await;
    let started = mgr2.run_startup_queues().await;
    assert!(started.contains(&boot_qid));
    wait_for_tasks_completed(&mut ws2, std::slice::from_ref(&boot_tid), Duration::from_secs(6)).await;

    let mut seq2 = 0u64;
    let tasks2 = list_tasks(&mut ws2, &mut seq2).await;
    let boot_t = tasks2.iter().find(|t| t.task_id == boot_tid).unwrap();
    assert_eq!(std::fs::read(&boot_t.output_path).unwrap(), *payload);

    let _ = std::fs::remove_dir_all(&dir);
}
