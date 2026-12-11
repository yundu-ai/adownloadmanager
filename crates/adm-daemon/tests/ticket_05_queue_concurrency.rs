mod common;

use adm_ipc::{MessageBody, MAIN_QUEUE_ID};
use adm_store::TaskStore;
use common::{
    list_tasks, make_payload, send_req, spawn_daemon_with_store, temp_test_dir, ThrottledServer,
};
use std::collections::HashMap;
use tokio::time::{sleep, timeout, Duration};

#[tokio::test]
async fn main_queue_enforces_max_concurrent_and_auto_promotes_queued_tasks() {
    let dir = temp_test_dir("concurrency");
    let token = "aaaa1111bbbb2222cccc3333dddd4444";

    let mut payloads = HashMap::new();
    for i in 1..=4u8 {
        payloads.insert(format!("f{i}.bin"), make_payload(i, 64 * 1024));
    }
    let server = ThrottledServer::spawn(payloads.clone(), 20).await;
    let (addr, _mgr) =
        spawn_daemon_with_store(dir.clone(), TaskStore::open_in_memory().unwrap(), token).await;
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/?token={token}"))
        .await
        .unwrap();
    let mut seq = 0u64;

    // 1. Default Main Queue exists with max_concurrent = 4; update it to 2.
    seq += 1;
    let q_init = send_req(&mut ws, seq, MessageBody::ListQueues).await;
    let MessageBody::QueueList { queues } = q_init.body else {
        panic!("expected QueueList, got {:?}", q_init.body);
    };
    assert!(queues
        .iter()
        .any(|q| q.queue_id == MAIN_QUEUE_ID && q.max_concurrent == 4 && q.running));

    seq += 1;
    let q_upd = send_req(
        &mut ws,
        seq,
        MessageBody::UpdateQueue {
            queue_id: MAIN_QUEUE_ID.into(),
            max_concurrent: 2,
        },
    )
    .await;
    let MessageBody::QueueList { queues } = q_upd.body else {
        panic!("expected QueueList, got {:?}", q_upd.body);
    };
    assert_eq!(
        queues
            .iter()
            .find(|q| q.queue_id == MAIN_QUEUE_ID)
            .unwrap()
            .max_concurrent,
        2
    );

    // 2. Submit 4 downloads while server holds body transfer.
    let mut task_ids = Vec::new();
    for i in 1..=4u8 {
        seq += 1;
        let dec = send_req(
            &mut ws,
            seq,
            MessageBody::DownloadFile {
                url: server.url(&format!("f{i}.bin")),
                filename: Some(format!("f{i}.bin")),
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
            accepted: true,
            task_id: Some(tid),
            ..
        } = dec.body
        else {
            panic!("expected accepted DownloadDecision, got {:?}", dec.body);
        };
        task_ids.push(tid);
    }

    // 3. Verify strictly 2 active ("downloading") and 2 "queued" in queue_order.
    sleep(Duration::from_millis(200)).await;
    let tasks = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(tasks.len(), 4);
    assert_eq!(
        tasks.iter().filter(|t| t.status == "downloading").count(),
        2
    );
    assert_eq!(tasks.iter().filter(|t| t.status == "queued").count(), 2);
    assert!(
        server.max_observed() <= 2,
        "mock server observed {} concurrent downloads (> 2)",
        server.max_observed()
    );
    for tid in &task_ids[2..] {
        let t = tasks.iter().find(|t| &t.task_id == tid).unwrap();
        assert_eq!(t.status, "queued");
        assert_eq!(t.queue_id, MAIN_QUEUE_ID);
    }

    // 4. Release the gate and wait for auto-promotion to complete all 4 downloads.
    server.release();
    timeout(Duration::from_secs(15), async {
        loop {
            let cur = list_tasks(&mut ws, &mut seq).await;
            let running = cur.iter().filter(|t| t.status == "downloading").count();
            assert!(running <= 2, "more than 2 active downloads: {cur:?}");
            if cur.iter().all(|t| t.status == "completed") {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("all 4 tasks should auto-promote and complete");

    assert!(server.max_observed() <= 2);
    let done_tasks = list_tasks(&mut ws, &mut seq).await;
    for i in 1..=4u8 {
        let name = format!("f{i}.bin");
        let task = done_tasks.iter().find(|t| t.filename == name).unwrap();
        assert_eq!(std::fs::read(&task.output_path).unwrap(), payloads[&name]);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn pause_active_task_and_increase_limit_both_promote_queued_tasks() {
    let dir = temp_test_dir("pause_and_resize");
    let token = "dddd1111eeee2222ffff3333aaaa4444";

    let mut payloads = HashMap::new();
    for i in 1..=3u8 {
        payloads.insert(format!("p{i}.bin"), make_payload(40 + i, 48 * 1024));
    }
    let server = ThrottledServer::spawn(payloads.clone(), 10).await;
    let (addr, _mgr) =
        spawn_daemon_with_store(dir.clone(), TaskStore::open_in_memory().unwrap(), token).await;
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/?token={token}"))
        .await
        .unwrap();
    let mut seq = 0u64;

    seq += 1;
    let _ = send_req(
        &mut ws,
        seq,
        MessageBody::UpdateQueue {
            queue_id: MAIN_QUEUE_ID.into(),
            max_concurrent: 1,
        },
    )
    .await;

    let mut ids = Vec::new();
    for i in 1..=3u8 {
        seq += 1;
        let dec = send_req(
            &mut ws,
            seq,
            MessageBody::DownloadFile {
                url: server.url(&format!("p{i}.bin")),
                filename: Some(format!("p{i}.bin")),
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
        ids.push(tid);
    }

    sleep(Duration::from_millis(160)).await;
    let t0 = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(t0.iter().find(|t| t.task_id == ids[0]).unwrap().status, "downloading");
    assert_eq!(t0.iter().find(|t| t.task_id == ids[1]).unwrap().status, "queued");
    assert_eq!(t0.iter().find(|t| t.task_id == ids[2]).unwrap().status, "queued");

    // Pausing task #1 immediately promotes task #2 while task #3 remains queued.
    seq += 1;
    let _ = send_req(
        &mut ws,
        seq,
        MessageBody::CancelTask {
            task_id: ids[0].clone(),
        },
    )
    .await;
    sleep(Duration::from_millis(160)).await;
    let t1 = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(t1.iter().find(|t| t.task_id == ids[0]).unwrap().status, "paused");
    assert_eq!(t1.iter().find(|t| t.task_id == ids[1]).unwrap().status, "downloading");
    assert_eq!(t1.iter().find(|t| t.task_id == ids[2]).unwrap().status, "queued");

    // Increasing max_concurrent from 1 to 2 immediately promotes task #3.
    seq += 1;
    let _ = send_req(
        &mut ws,
        seq,
        MessageBody::UpdateQueue {
            queue_id: MAIN_QUEUE_ID.into(),
            max_concurrent: 2,
        },
    )
    .await;
    sleep(Duration::from_millis(160)).await;
    let t2 = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(t2.iter().find(|t| t.task_id == ids[1]).unwrap().status, "downloading");
    assert_eq!(t2.iter().find(|t| t.task_id == ids[2]).unwrap().status, "downloading");

    server.release();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn stop_queue_pauses_active_tasks_and_blocks_promotion_until_start_queue() {
    let dir = temp_test_dir("stop_start");
    let token = "bbbb1111cccc2222dddd3333eeee4444";

    let mut payloads = HashMap::new();
    for i in 1..=4u8 {
        payloads.insert(format!("s{i}.bin"), make_payload(10 + i, 64 * 1024));
    }
    let server = ThrottledServer::spawn(payloads.clone(), 15).await;
    let (addr, _mgr) =
        spawn_daemon_with_store(dir.clone(), TaskStore::open_in_memory().unwrap(), token).await;
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/?token={token}"))
        .await
        .unwrap();
    let mut seq = 0u64;

    seq += 1;
    let _ = send_req(
        &mut ws,
        seq,
        MessageBody::UpdateQueue {
            queue_id: MAIN_QUEUE_ID.into(),
            max_concurrent: 2,
        },
    )
    .await;

    for i in 1..=4u8 {
        seq += 1;
        let _ = send_req(
            &mut ws,
            seq,
            MessageBody::DownloadFile {
                url: server.url(&format!("s{i}.bin")),
                filename: Some(format!("s{i}.bin")),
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
    }

    sleep(Duration::from_millis(180)).await;
    let before = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(before.iter().filter(|t| t.status == "downloading").count(), 2);
    assert_eq!(before.iter().filter(|t| t.status == "queued").count(), 2);

    seq += 1;
    let stop_reply = send_req(
        &mut ws,
        seq,
        MessageBody::StopQueue {
            queue_id: MAIN_QUEUE_ID.into(),
        },
    )
    .await;
    let MessageBody::QueueList { queues } = stop_reply.body else {
        panic!("expected QueueList after StopQueue");
    };
    assert!(!queues.iter().find(|q| q.queue_id == MAIN_QUEUE_ID).unwrap().running);

    sleep(Duration::from_millis(200)).await;
    let stopped_tasks = list_tasks(&mut ws, &mut seq).await;
    assert_eq!(stopped_tasks.iter().filter(|t| t.status == "downloading").count(), 0);
    assert_eq!(stopped_tasks.iter().filter(|t| t.status == "paused").count(), 2);
    assert_eq!(stopped_tasks.iter().filter(|t| t.status == "queued").count(), 2);

    server.reset_max_observed();
    server.release();
    seq += 1;
    let start_reply = send_req(
        &mut ws,
        seq,
        MessageBody::StartQueue {
            queue_id: MAIN_QUEUE_ID.into(),
        },
    )
    .await;
    let MessageBody::QueueList { queues } = start_reply.body else {
        panic!("expected QueueList after StartQueue");
    };
    assert!(queues.iter().find(|q| q.queue_id == MAIN_QUEUE_ID).unwrap().running);

    timeout(Duration::from_secs(15), async {
        loop {
            let cur = list_tasks(&mut ws, &mut seq).await;
            if cur.iter().all(|t| t.status == "completed") {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("all 4 tasks should finish after StartQueue");

    assert!(server.max_observed() <= 2);
    let done_tasks = list_tasks(&mut ws, &mut seq).await;
    for i in 1..=4u8 {
        let name = format!("s{i}.bin");
        let task = done_tasks.iter().find(|t| t.filename == name).unwrap();
        assert_eq!(std::fs::read(&task.output_path).unwrap(), payloads[&name]);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn restart_recovery_preserves_queued_tasks_and_queue_config_in_sqlite() {
    let dir = temp_test_dir("restart_recovery");
    let db_path = dir.join("adm.db");
    let token = "cccc1111dddd2222eeee3333ffff4444";

    let mut payloads = HashMap::new();
    for i in 1..=3u8 {
        payloads.insert(format!("r{i}.bin"), make_payload(20 + i, 48 * 1024));
    }
    let server = ThrottledServer::spawn(payloads.clone(), 10).await;

    let dir1 = dir.clone();
    let db_path1 = db_path.clone();
    let urls: Vec<String> = (1..=3u8).map(|i| server.url(&format!("r{i}.bin"))).collect();
    let token_owned = token.to_string();
    tokio::task::spawn_blocking(move || {
        let rt1 = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        rt1.block_on(async move {
            let store1 = TaskStore::open(&db_path1).unwrap();
            let (addr1, _mgr1) = spawn_daemon_with_store(dir1, store1, &token_owned).await;
            let (mut ws1, _) =
                tokio_tungstenite::connect_async(format!("ws://{addr1}/?token={token_owned}"))
                    .await
                    .unwrap();
            let mut seq = 0u64;

            seq += 1;
            let _ = send_req(
                &mut ws1,
                seq,
                MessageBody::UpdateQueue {
                    queue_id: MAIN_QUEUE_ID.into(),
                    max_concurrent: 1,
                },
            )
            .await;

            for (idx, u) in urls.into_iter().enumerate() {
                let i = idx + 1;
                seq += 1;
                let _ = send_req(
                    &mut ws1,
                    seq,
                    MessageBody::DownloadFile {
                        url: u,
                        filename: Some(format!("r{i}.bin")),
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
            }

            sleep(Duration::from_millis(180)).await;
            let before = list_tasks(&mut ws1, &mut seq).await;
            assert_eq!(before.iter().filter(|t| t.status == "downloading").count(), 1);
            assert_eq!(before.iter().filter(|t| t.status == "queued").count(), 2);
        });
        rt1.shutdown_background();
    })
    .await
    .unwrap();
    assert!(server.current_active() <= 1);

    let store2 = TaskStore::open(&db_path).unwrap();
    let (addr2, _mgr2) = spawn_daemon_with_store(dir.clone(), store2, token).await;
    let (mut ws2, _) = tokio_tungstenite::connect_async(format!("ws://{addr2}/?token={token}"))
        .await
        .unwrap();
    let mut seq = 0u64;

    seq += 1;
    let q_reply = send_req(&mut ws2, seq, MessageBody::ListQueues).await;
    let MessageBody::QueueList { queues } = q_reply.body else {
        panic!("expected QueueList");
    };
    let main_q = queues.iter().find(|q| q.queue_id == MAIN_QUEUE_ID).unwrap();
    assert_eq!(main_q.max_concurrent, 1);

    let recovered = list_tasks(&mut ws2, &mut seq).await;
    assert_eq!(recovered.len(), 3);
    assert_eq!(recovered.iter().filter(|t| t.status == "paused").count(), 1);
    assert_eq!(recovered.iter().filter(|t| t.status == "queued").count(), 2);

    server.release();
    seq += 1;
    let _ = send_req(
        &mut ws2,
        seq,
        MessageBody::StartQueue {
            queue_id: MAIN_QUEUE_ID.into(),
        },
    )
    .await;

    timeout(Duration::from_secs(15), async {
        loop {
            let cur = list_tasks(&mut ws2, &mut seq).await;
            if cur.iter().all(|t| t.status == "completed") {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("recovered tasks should finish after StartQueue");

    let done_tasks = list_tasks(&mut ws2, &mut seq).await;
    for i in 1..=3u8 {
        let name = format!("r{i}.bin");
        let task = done_tasks.iter().find(|t| t.filename == name).unwrap();
        assert_eq!(std::fs::read(&task.output_path).unwrap(), payloads[&name]);
    }

    let _ = std::fs::remove_dir_all(&dir);
}
