use crate::{classify_category, default_queue_id, unix_now, StoredTask, TaskStore};
use adm_ipc::TaskCompletionAction;
use std::collections::HashMap;

#[test]
fn sqlite_crud_and_crash_recovery_roundtrip() {
    let store = TaskStore::open_in_memory().unwrap();
    let now = unix_now();
    let task = StoredTask {
        task_id: "t-1".into(),
        url: "https://example.com/archive.zip".into(),
        filename: "archive.zip".into(),
        output_path: r"C:\Downloads\archive.zip".into(),
        category: classify_category("archive.zip", "file"),
        queue_id: default_queue_id(),
        queue_order: 1,
        task_kind: "file".into(),
        status: "downloading".into(),
        downloaded_bytes: 1024,
        total_bytes: Some(4096),
        total_splits: 2,
        max_connections: 8,
        speed_limit_bps: None,
        headers: HashMap::from([("Referer".into(), "https://example.com".into())]),
        method: "POST".into(),
        post_body_b64: Some("Zm9vPWJhcg==".into()),
        referer: Some("https://example.com".into()),
        description: Some("Release archive".into()),
        expected_checksum: None,
        actual_checksum: None,
        checksum_status: None,
        post_process_result: None,
        media_selection_json: None,
        last_attempt_at: None,
        retry_count: 0,
        ignore_quota: false,
        force_sync_without_validator: false,
        completion_action: TaskCompletionAction::None,
        is_live_recording: false,
        recorded_duration_secs: 0,
        server_last_modified: None,
        server_etag: None,
        subtitle_attachments_json: None,
        open_publish_draft_on_complete: false,
        created_at: now,
        updated_at: now,
    };
    assert_eq!(task.category, "Compressed");
    store.upsert_task(&task).unwrap();
    assert!(store.update_task_speed_limit("t-1", Some(65_536)).unwrap());
    assert_eq!(
        store.get_task("t-1").unwrap().unwrap().speed_limit_bps,
        Some(65_536)
    );
    store
        .update_progress("t-1", 2048, Some(4096), 3, "downloading")
        .unwrap();

    let recovered = store.recover_interrupted_tasks().unwrap();
    assert_eq!(recovered, 1);

    let loaded = store.get_task("t-1").unwrap().unwrap();
    assert_eq!(loaded.status, "paused");
    assert_eq!(loaded.downloaded_bytes, 2048);
    assert_eq!(loaded.total_splits, 3);
    assert_eq!(loaded.referer.as_deref(), Some("https://example.com"));
    assert_eq!(loaded.description.as_deref(), Some("Release archive"));

    assert!(store.delete_task("t-1").unwrap());
    assert!(store.list_tasks().unwrap().is_empty());

    for (id, st) in [
        ("c1", "completed"),
        ("c2", "completed (hls/native)"),
        ("s1", "skipped"),
        ("p1", "paused"),
        ("f1", "failed: 404"),
    ] {
        let mut row = task.clone();
        row.task_id = id.into();
        row.status = st.into();
        store.upsert_task(&row).unwrap();
    }
    assert_eq!(store.delete_completed_tasks().unwrap(), 3);
    let left: Vec<String> = store
        .list_tasks()
        .unwrap()
        .into_iter()
        .map(|t| t.task_id)
        .collect();
    assert_eq!(left.len(), 2);
    assert!(left.contains(&"p1".to_string()) && left.contains(&"f1".to_string()));
}

#[test]
fn clamps_u64_fields_quota_and_saturates_queue_order() {
    let store = TaskStore::open_in_memory().unwrap();
    let now = unix_now();
    let max_i64_u64 = i64::MAX as u64;

    let task = StoredTask {
        task_id: "t-max".into(),
        url: "https://example.com/huge.bin".into(),
        filename: "huge.bin".into(),
        output_path: "/tmp/huge.bin".into(),
        category: "General".into(),
        queue_id: default_queue_id(),
        queue_order: i64::MAX,
        task_kind: "file".into(),
        status: "queued".into(),
        downloaded_bytes: u64::MAX,
        total_bytes: Some(u64::MAX),
        total_splits: u64::MAX,
        max_connections: 4,
        speed_limit_bps: Some(u64::MAX),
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
        completion_action: TaskCompletionAction::None,
        is_live_recording: false,
        recorded_duration_secs: 0,
        server_last_modified: None,
        server_etag: None,
        subtitle_attachments_json: None,
        open_publish_draft_on_complete: false,
        created_at: now,
        updated_at: now,
    };

    store.upsert_task(&task).unwrap();
    let loaded = store.get_task("t-max").unwrap().unwrap();
    assert_eq!(loaded.downloaded_bytes, max_i64_u64);
    assert_eq!(loaded.total_bytes, Some(max_i64_u64));
    assert_eq!(loaded.speed_limit_bps, Some(max_i64_u64));

    assert!(store.update_task_speed_limit("t-max", Some(u64::MAX)).unwrap());
    assert_eq!(
        store.get_task("t-max").unwrap().unwrap().speed_limit_bps,
        Some(max_i64_u64)
    );

    // Queue order at i64::MAX must saturate instead of panicking on overflow.
    assert_eq!(store.next_queue_order(&default_queue_id()).unwrap(), i64::MAX);

    // Huge quota bytes must never wrap negative and deduct from the ledger.
    store.record_quota_bytes(100, 1_000).unwrap();
    store.record_quota_bytes(100, u64::MAX).unwrap();
    assert_eq!(store.sum_quota_bytes_since(100).unwrap(), max_i64_u64);

    store.record_quota_bytes(200, max_i64_u64 - 10).unwrap();
    store.record_quota_bytes(200, 50).unwrap();
    assert_eq!(store.sum_quota_bytes_in_range(200, 200).unwrap(), max_i64_u64);
}
