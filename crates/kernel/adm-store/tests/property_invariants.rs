use adm_ipc::TaskCompletionAction;
use adm_store::{default_queue_id, StoredTask, TaskStore, CURRENT_SCHEMA_VERSION};
use proptest::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_temp_dir(tag: &str) -> PathBuf {
    let seq = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "adm-store-prop-{tag}-{}-{seq}",
        std::process::id()
    ))
}

fn sample_task(task_id: &str, downloaded: u64, total: Option<u64>, speed_limit: Option<u64>) -> StoredTask {
    StoredTask {
        task_id: task_id.to_string(),
        url: "https://example.com/archive.zip".to_string(),
        filename: "archive.zip".to_string(),
        output_path: "/tmp/archive.zip".to_string(),
        category: "Compressed".to_string(),
        queue_id: default_queue_id(),
        queue_order: 1,
        task_kind: "file".to_string(),
        status: "queued".to_string(),
        downloaded_bytes: downloaded,
        total_bytes: total,
        total_splits: 1,
        max_connections: 4,
        speed_limit_bps: speed_limit,
        headers: HashMap::new(),
        method: "GET".to_string(),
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
        created_at: 1_700_000_000,
        updated_at: 1_700_000_000,
    }
}

fn edge_u64_strategy() -> impl Strategy<Value = u64> {
    prop_oneof![
        0u64..=10_000,
        (i64::MAX as u64 - 16)..=u64::MAX,
        any::<u64>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    // P-37: TaskStore::open on random corrupted bytes never panics and recovers to a valid DB passing integrity check.
    #[test]
    fn p37_open_recovers_from_random_corrupted_bytes(
        corrupt_bytes in prop::collection::vec(any::<u8>(), 1..4096),
    ) {
        let dir = unique_temp_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("adm.db");
        std::fs::write(&db_path, &corrupt_bytes).unwrap();

        let store = TaskStore::open(&db_path)
            .expect("TaskStore::open must recover from arbitrary corrupted bytes");
        prop_assert_eq!(store.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);

        let task = sample_task("recovered-task", 128, Some(1024), Some(4096));
        store.upsert_task(&task).unwrap();
        let loaded = store.get_task("recovered-task").unwrap().expect("task persisted after recovery");
        prop_assert_eq!(loaded.downloaded_bytes, 128);
        prop_assert_eq!(loaded.total_bytes, Some(1024));
        prop_assert_eq!(loaded.speed_limit_bps, Some(4096));
        drop(store);

        // Re-opening the recovered DB must also pass integrity check cleanly.
        let reopened = TaskStore::open(&db_path).expect("recovered DB must reopen cleanly");
        prop_assert_eq!(reopened.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);
        prop_assert!(reopened.get_task("recovered-task").unwrap().is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // u64 clamping roundtrip property: speed_limit_bps, total_bytes, downloaded_bytes, and quota
    // saturate at i64::MAX and never wrap negative.
    #[test]
    fn u64_clamping_roundtrip_never_wraps_negative(
        downloaded in edge_u64_strategy(),
        total in prop::option::of(edge_u64_strategy()),
        speed_limit in prop::option::of(edge_u64_strategy()),
        updated_speed in prop::option::of(edge_u64_strategy()),
        quota_a in edge_u64_strategy(),
        quota_b in edge_u64_strategy(),
    ) {
        let store = TaskStore::open_in_memory().unwrap();
        let cap = i64::MAX as u64;

        let task = sample_task("clamp-task", downloaded, total, speed_limit);
        store.upsert_task(&task).unwrap();
        let loaded = store.get_task("clamp-task").unwrap().unwrap();
        prop_assert_eq!(loaded.downloaded_bytes, downloaded.min(cap));
        prop_assert_eq!(loaded.total_bytes, total.map(|v| v.min(cap)));
        prop_assert_eq!(loaded.speed_limit_bps, speed_limit.map(|v| v.min(cap)));

        store.update_task_speed_limit("clamp-task", updated_speed).unwrap();
        let loaded2 = store.get_task("clamp-task").unwrap().unwrap();
        prop_assert_eq!(loaded2.speed_limit_bps, updated_speed.map(|v| v.min(cap)));

        store.record_quota_bytes(100, quota_a).unwrap();
        store.record_quota_bytes(100, quota_b).unwrap();
        let sum = store.sum_quota_bytes_since(0).unwrap();
        let expected_quota = quota_a.min(cap).saturating_add(quota_b.min(cap)).min(cap);
        prop_assert_eq!(sum, expected_quota);
    }
}
