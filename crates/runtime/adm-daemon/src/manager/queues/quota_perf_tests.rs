use crate::manager::DownloadManager;
use crate::ws_server::run_ws_server_on_listener;
use adm_ipc::{DownloadQuotaConfig, Envelope, MessageBody, TaskStatusDto, MAIN_QUEUE_ID};
use adm_platform::FakeOsPlatform;
use adm_store::{unix_now, StoredTask, TaskStore};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;

fn temp_bench_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_bench_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
#[ignore = "release-mode microbenchmark"]
async fn bench_quota_50k_disabled_and_enabled() {
    let dir = temp_bench_dir("quota");
    let db_path = dir.join("quota.db");
    let store = TaskStore::open(&db_path).unwrap();
    let mgr = DownloadManager::with_platform(
        dir.join("dl"),
        "bench_tok".into(),
        0,
        store,
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();

    const N: usize = 50_000;
    const CHUNK: u64 = 16 * 1024;

    // 1. Disabled fastpath (default: enabled = false)
    let t0 = Instant::now();
    let mut hits_disabled = 0usize;
    for _ in 0..N {
        if mgr.record_quota_bytes_and_check(CHUNK) {
            hits_disabled += 1;
        }
    }
    let dt_disabled = t0.elapsed();
    assert_eq!(hits_disabled, 0);

    // 2. Enabled hotpath (limit = 10 GiB so 50k * 16KiB = 800 MiB stays under limit)
    let mut settings = mgr.settings().await;
    settings.download_quota = DownloadQuotaConfig {
        enabled: true,
        limit_mb: 10 * 1024,
        window_hours: 1,
    };
    mgr.apply_settings(settings).await.unwrap();

    let t1 = Instant::now();
    let mut hits_enabled = 0usize;
    for _ in 0..N {
        if mgr.record_quota_bytes_and_check(CHUNK) {
            hits_enabled += 1;
        }
    }
    let dt_enabled = t1.elapsed();
    assert_eq!(hits_enabled, 0);

    // Verify exact total via quota_status_message
    let msg = mgr.quota_status_message().await;
    if let MessageBody::QuotaStatus { used_bytes, .. } = msg {
        assert_eq!(used_bytes, (N as u64) * CHUNK);
    } else {
        panic!("expected QuotaStatus");
    }

    println!(
        "[BENCH] quota 50k disabled: {:.3} ms ({:.1} ns/op)",
        dt_disabled.as_secs_f64() * 1000.0,
        dt_disabled.as_nanos() as f64 / N as f64
    );
    println!(
        "[BENCH] quota 50k enabled:  {:.3} ms ({:.1} ns/op)",
        dt_enabled.as_secs_f64() * 1000.0,
        dt_enabled.as_nanos() as f64 / N as f64
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
#[ignore = "release-mode microbenchmark"]
async fn bench_batch_500_reorder_and_delete() {
    let dir = temp_bench_dir("batch500");
    let db_path = dir.join("batch.db");
    let store = TaskStore::open(&db_path).unwrap();
    let now = unix_now();
    const COUNT: usize = 500;

    let mut ids = Vec::with_capacity(COUNT);
    for i in 0..COUNT {
        let tid = format!("task-{i:04}");
        let stored = StoredTask {
            task_id: tid.clone(),
            url: format!("https://example.com/file_{i}.bin"),
            filename: format!("file_{i}.bin"),
            output_path: dir.join(format!("dl/file_{i}.bin")).display().to_string(),
            category: "General".into(),
            queue_id: MAIN_QUEUE_ID.into(),
            queue_order: (i as i64) + 1,
            task_kind: "file".into(),
            status: "completed".into(),
            downloaded_bytes: 1024,
            total_bytes: Some(1024),
            total_splits: 1,
            max_connections: 4,
            speed_limit_bps: None,
            headers: HashMap::new(),
            method: "GET".into(),
            post_body_b64: None,
            referer: None,
            description: None,
            expected_checksum: None,
            actual_checksum: None,
            checksum_status: None,
            post_process_result: None,
            media_selection_json: None,
            last_attempt_at: None,
            retry_count: 0,
            ignore_quota: false,
            force_sync_without_validator: false,
            completion_action: Default::default(),
            is_live_recording: false,
            recorded_duration_secs: 0,
            server_last_modified: None,
            server_etag: None,
            subtitle_attachments_json: None,
            open_publish_draft_on_complete: false,
            created_at: now,
            updated_at: now,
        };
        store.upsert_task(&stored).unwrap();
        ids.push(tid);
    }

    let mgr = DownloadManager::with_platform(
        dir.join("dl"),
        "bench_tok".into(),
        0,
        store,
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();

    let reversed: Vec<String> = ids.iter().rev().cloned().collect();
    let t_reorder = Instant::now();
    mgr.reorder_queue_tasks(MAIN_QUEUE_ID, &reversed)
        .await
        .unwrap();
    let dt_reorder = t_reorder.elapsed();

    let t_delete = Instant::now();
    let removed = mgr.clear_completed_tasks(false).await;
    let dt_delete = t_delete.elapsed();
    assert_eq!(removed, COUNT);
    assert!(mgr.list_tasks_snapshot().await.is_empty());

    println!(
        "[BENCH] reorder 500 tasks:       {:.3} ms",
        dt_reorder.as_secs_f64() * 1000.0
    );
    println!(
        "[BENCH] clear_completed 500:     {:.3} ms",
        dt_delete.as_secs_f64() * 1000.0
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
#[ignore = "release-mode microbenchmark"]
async fn bench_ws_broadcast_fanout_8_clients() {
    let dir = temp_bench_dir("ws_fanout");
    let store = TaskStore::open_in_memory().unwrap();
    let token = "bench_ws_tok";
    let mgr = DownloadManager::with_platform(
        dir.join("dl"),
        token.into(),
        0,
        store,
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv_mgr = mgr.clone();
    let srv_handle = tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, srv_mgr).await;
    });

    const CLIENTS: usize = 8;
    const MSGS: usize = 500;

    let mut handles = Vec::with_capacity(CLIENTS);
    let url = format!("ws://{addr}/?token={token}");
    let barrier = Arc::new(tokio::sync::Barrier::new(CLIENTS + 1));

    for _ in 0..CLIENTS {
        let u = url.clone();
        let b = barrier.clone();
        handles.push(tokio::spawn(async move {
            let (ws, _) = connect_async(&u).await.unwrap();
            let (_, mut read) = ws.split();
            b.wait().await;
            let mut got = 0usize;
            while got < MSGS {
                if let Some(Ok(tokio_tungstenite::tungstenite::Message::Text(_))) = read.next().await
                {
                    got += 1;
                }
            }
        }));
    }

    barrier.wait().await;
    // Give server tasks a tiny moment to enter select! loop
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;

    let sample_dto = TaskStatusDto {
        task_id: "task-bench-1".into(),
        url: "https://cdn.example.com/archive/large-release-v2.0.0-macos-arm64.tar.zst".into(),
        filename: "large-release-v2.0.0-macos-arm64.tar.zst".into(),
        output_path: "/tmp/downloads/large-release-v2.0.0-macos-arm64.tar.zst".into(),
        category: "Compressed".into(),
        queue_id: MAIN_QUEUE_ID.into(),
        queue_order: 1,
        task_kind: "file".into(),
        downloaded_bytes: 123_456_789,
        total_bytes: Some(500_000_000),
        speed_bps: 42_000_000,
        active_workers: 8,
        total_splits: 16,
        status: "downloading".into(),
        speed_limit_bps: None,
        completion_action: Default::default(),
        created_at: 1_790_000_000,
        last_attempt_at: Some(1_790_000_001),
        retry_count: 0,
        ignore_quota: false,
        force_sync_without_validator: false,
        is_live_recording: false,
        recorded_duration_secs: 0,
        server_last_modified: None,
        referer: Some("https://example.com/releases".into()),
        description: Some("Benchmark payload".into()),
        expected_checksum: None,
        actual_checksum: None,
        checksum_status: None,
        post_process_result: None,
        awaiting_address_refresh: false,
        headers: HashMap::new(),
        segments: vec![],
        protocol_label: Some("HTTP/2".into()),
        probe_summary: None,
        trace_logs: vec![],
    };

    let t0 = Instant::now();
    for seq in 0..MSGS {
        let _ = mgr.events_tx.send(Envelope::request(
            seq as u64,
            MessageBody::TaskProgress {
                task_id: sample_dto.task_id.clone(),
                url: sample_dto.url.clone(),
                filename: sample_dto.filename.clone(),
                output_path: sample_dto.output_path.clone(),
                downloaded_bytes: sample_dto.downloaded_bytes + seq as u64,
                total_bytes: sample_dto.total_bytes,
                speed_bps: sample_dto.speed_bps,
                active_workers: sample_dto.active_workers,
                total_splits: sample_dto.total_splits,
                status: sample_dto.status.clone(),
                is_live_recording: false,
                recorded_duration_secs: 0,
                segments: vec![],
            },
        ));
        if seq % 64 == 63 {
            tokio::task::yield_now().await;
        }
    }
    for h in handles {
        h.await.unwrap();
    }
    let dt = t0.elapsed();
    srv_handle.abort();

    println!(
        "[BENCH] ws broadcast 500 msgs x 8 clients: {:.3} ms ({:.1} us/broadcast)",
        dt.as_secs_f64() * 1000.0,
        dt.as_micros() as f64 / MSGS as f64
    );

    let _ = std::fs::remove_dir_all(&dir);
}
