use adm_store::{AppSettings, TaskStore, CURRENT_SCHEMA_VERSION};
use rusqlite::Connection;
use std::path::PathBuf;

fn temp_db_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_store_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn migrates_legacy_unversioned_db_preserving_tasks_and_settings() {
    let dir = temp_db_dir("legacy");
    let db_path = dir.join("adm.db");

    // Create a legacy v0 database (no schema_version / user_version == 0).
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE tasks (
                task_id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                filename TEXT NOT NULL,
                output_path TEXT NOT NULL,
                category TEXT NOT NULL,
                task_kind TEXT NOT NULL,
                status TEXT NOT NULL,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                total_bytes INTEGER,
                total_splits INTEGER NOT NULL DEFAULT 0,
                max_connections INTEGER NOT NULL DEFAULT 8,
                speed_limit_bps INTEGER,
                headers_json TEXT NOT NULL DEFAULT '{}',
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tasks (task_id, url, filename, output_path, category, task_kind, status, downloaded_bytes, total_bytes, total_splits, max_connections, headers_json, created_at, updated_at)
             VALUES ('legacy-1', 'https://example.com/a.zip', 'a.zip', '/tmp/a.zip', 'Compressed', 'file', 'paused', 512, 2048, 2, 8, '{}', 100, 100)",
            [],
        )
        .unwrap();
        let mut s = AppSettings::default();
        s.language = "en".into();
        s.default_max_connections = 16;
        conn.execute(
            "INSERT INTO app_settings (key, value_json) VALUES ('main', ?1)",
            [serde_json::to_string(&s).unwrap()],
        )
        .unwrap();
    }

    let store = TaskStore::open(&db_path).expect("legacy db should migrate cleanly");
    assert_eq!(store.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);
    let tasks = store.list_tasks().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].task_id, "legacy-1");
    assert_eq!(tasks[0].downloaded_bytes, 512);
    assert_eq!(tasks[0].queue_id, "main");
    assert!(tasks[0].queue_order >= 1);

    let queues = store.list_queues().unwrap();
    assert_eq!(queues.len(), 1);
    assert_eq!(queues[0].queue_id, "main");
    assert_eq!(queues[0].max_concurrent, 4);
    assert!(queues[0].running);

    let loaded_settings = store.load_settings().unwrap();
    assert_eq!(loaded_settings.language, "en");
    assert_eq!(loaded_settings.default_max_connections, 16);

    let categories = store.list_categories().unwrap();
    assert_eq!(categories.len(), 6);
    assert!(categories.iter().any(|c| c.id == "compressed" && c.save_dir == "Compressed"));
    assert!(categories.iter().any(|c| c.id == "general" && c.save_dir == "General"));

    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn backs_up_corrupt_database_to_bak_and_rebuilds_clean_store() {
    let dir = temp_db_dir("corrupt");
    let db_path = dir.join("adm.db");
    let corrupt_bytes = b"definitely-not-a-valid-sqlite-database-header";
    std::fs::write(&db_path, corrupt_bytes).unwrap();

    let store = TaskStore::open(&db_path).expect("corrupt db should auto-backup and rebuild");
    assert_eq!(store.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);
    assert!(store.list_tasks().unwrap().is_empty());

    let bak_path = dir.join("adm.db.bak");
    assert!(bak_path.exists(), "corrupt db must be backed up to adm.db.bak");
    assert_eq!(std::fs::read(&bak_path).unwrap(), corrupt_bytes);

    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn preserves_partial_legacy_settings_json_when_fields_missing() {
    let dir = temp_db_dir("partial_settings");
    let db_path = dir.join("adm.db");
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL);",
        )
        .unwrap();
        // Legacy settings JSON missing newer fields like proxy_username / proxy_password
        conn.execute(
            "INSERT INTO app_settings (key, value_json) VALUES ('main', ?1)",
            [r#"{"language":"en","default_max_connections":12}"#],
        )
        .unwrap();
    }

    let store = TaskStore::open(&db_path).unwrap();
    let loaded = store.load_settings().unwrap();
    assert_eq!(loaded.language, "en");
    assert_eq!(loaded.default_max_connections, 12);
    assert!(!loaded.speed_limiter_enabled);
    assert!(!loaded.capture_extensions.is_empty());
    assert_eq!(loaded.conflict_policy, adm_ipc::ConflictPolicy::AutoRename);

    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recover_interrupted_tasks_preserves_queued_state_and_queue_settings() {
    let store = TaskStore::open_in_memory().unwrap();
    assert!(store.update_queue_max_concurrent("main", 2).unwrap());
    assert!(store.set_queue_running("main", false).unwrap());

    let now = adm_store::unix_now();
    let make = |id: &str, order: i64, status: &str| adm_store::StoredTask {
        task_id: id.into(),
        url: format!("https://example.com/{id}.bin"),
        filename: format!("{id}.bin"),
        output_path: format!("/tmp/{id}.bin"),
        category: "General".into(),
        queue_id: "main".into(),
        queue_order: order,
        task_kind: "file".into(),
        status: status.into(),
        downloaded_bytes: 0,
        total_bytes: Some(1024),
        total_splits: 0,
        max_connections: 4,
        speed_limit_bps: None,
        headers: std::collections::HashMap::new(),
        method: "GET".into(),
        post_body_b64: None,
        referer: None,
        description: None,
        expected_checksum: None,
        actual_checksum: None,
        checksum_status: None,
        post_process_result: None,
        media_selection_json: None,
        created_at: now,
        updated_at: now,
    };

    store.upsert_task(&make("t-dl", 1, "downloading")).unwrap();
    store.upsert_task(&make("t-q1", 2, "queued")).unwrap();
    store.upsert_task(&make("t-q2", 3, "queued")).unwrap();

    let recovered = store.recover_interrupted_tasks().unwrap();
    assert_eq!(recovered, 1);

    assert_eq!(store.get_task("t-dl").unwrap().unwrap().status, "paused");
    assert_eq!(store.get_task("t-q1").unwrap().unwrap().status, "queued");
    assert_eq!(store.get_task("t-q2").unwrap().unwrap().status, "queued");

    let main_q = store.get_queue("main").unwrap().unwrap();
    assert_eq!(main_q.max_concurrent, 2);
    assert!(!main_q.running);
}
