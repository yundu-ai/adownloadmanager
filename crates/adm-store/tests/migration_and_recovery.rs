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
        last_attempt_at: None,
        retry_count: 0,
        ignore_quota: false,
        force_sync_without_validator: false,
        completion_action: adm_ipc::TaskCompletionAction::None,
        is_live_recording: false,
        recorded_duration_secs: 0,
        server_last_modified: None,
        server_etag: None,
        subtitle_attachments_json: None,
        open_publish_draft_on_complete: false,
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

#[test]
fn migrates_v10_db_to_v11_and_persists_task_queue_template_and_quota_fields() {
    let dir = temp_db_dir("v10_to_v11");
    let db_path = dir.join("adm.db");

    // Seed a realistic pre-v11 (schema_version = 10) database without any v11 columns/tables.
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE tasks (
                task_id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                filename TEXT NOT NULL,
                output_path TEXT NOT NULL,
                category TEXT NOT NULL,
                queue_id TEXT NOT NULL DEFAULT 'main',
                queue_order INTEGER NOT NULL DEFAULT 1,
                task_kind TEXT NOT NULL,
                status TEXT NOT NULL,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                total_bytes INTEGER,
                total_splits INTEGER NOT NULL DEFAULT 0,
                max_connections INTEGER NOT NULL DEFAULT 8,
                speed_limit_bps INTEGER,
                headers_json TEXT NOT NULL DEFAULT '{}',
                method TEXT NOT NULL DEFAULT 'GET',
                post_body_b64 TEXT,
                referer TEXT,
                description TEXT,
                expected_checksum TEXT,
                actual_checksum TEXT,
                checksum_status TEXT,
                post_process_result TEXT,
                media_selection_json TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE queues (
                queue_id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                max_concurrent INTEGER NOT NULL DEFAULT 4,
                running INTEGER NOT NULL DEFAULT 1,
                schedule_json TEXT,
                completion_action TEXT NOT NULL DEFAULT 'none',
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE categories (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                extensions_json TEXT NOT NULL DEFAULT '[]',
                save_dir TEXT NOT NULL DEFAULT '',
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE grabber_projects (
                project_id TEXT PRIMARY KEY,
                config_json TEXT NOT NULL,
                state TEXT NOT NULL DEFAULT 'idle',
                pages_crawled INTEGER NOT NULL DEFAULT 0,
                resources_json TEXT NOT NULL DEFAULT '[]',
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE app_settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL);
            INSERT INTO queues (queue_id, name, max_concurrent, running, created_at, updated_at)
                VALUES ('main', 'Main Queue', 4, 1, 100, 100);
            INSERT INTO categories (id, name, extensions_json, save_dir, sort_order)
                VALUES ('general', 'General', '[]', 'General', 100);
            INSERT INTO tasks (task_id, url, filename, output_path, category, task_kind, status, created_at, updated_at)
                VALUES ('v10-task', 'https://example.com/old.bin', 'old.bin', '/tmp/old.bin', 'General', 'file', 'paused', 100, 100);",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 10u32).unwrap();
    }

    // Open with v11 TaskStore -> migrates cleanly and preserves v10 rows with v11 defaults.
    {
        let store = TaskStore::open(&db_path).expect("v10 db should migrate cleanly to v11");
        assert_eq!(store.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);

        let old_task = store.get_task("v10-task").unwrap().unwrap();
        assert_eq!(old_task.completion_action, adm_ipc::TaskCompletionAction::None);
        assert_eq!(old_task.retry_count, 0);
        assert!(!old_task.ignore_quota);
        assert!(!old_task.is_live_recording);

        // Persist task completion_action and extended v11 fields.
        assert!(store
            .update_task_completion_action("v10-task", adm_ipc::TaskCompletionAction::Shutdown)
            .unwrap());

        let now = adm_store::unix_now();
        store
            .upsert_task(&adm_store::StoredTask {
                task_id: "v11-live".into(),
                url: "https://live.example.com/stream.m3u8".into(),
                filename: "stream.mp4".into(),
                output_path: "/tmp/stream.mp4".into(),
                category: "Video".into(),
                queue_id: "sync-docs".into(),
                queue_order: 1,
                task_kind: "media".into(),
                status: "paused".into(),
                downloaded_bytes: 4096,
                total_bytes: None,
                total_splits: 2,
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
                last_attempt_at: Some(1_700_000_123),
                retry_count: 2,
                ignore_quota: true,
                force_sync_without_validator: true,
                completion_action: adm_ipc::TaskCompletionAction::RevealInFolder,
                is_live_recording: true,
                recorded_duration_secs: 95,
                server_last_modified: Some("Wed, 21 Oct 2015 07:28:00 GMT".into()),
                server_etag: Some("\"v12-etag\"".into()),
                subtitle_attachments_json: None,
                open_publish_draft_on_complete: false,
                created_at: now,
                updated_at: now,
            })
            .unwrap();

        // Persist Sync Queue with all v11 schedule/retry/completion fields.
        let mut sched = adm_ipc::QueueScheduleDto::default();
        sched.start_on_startup = true;
        sched.one_time_date = Some("2026-12-25".into());
        sched.wake_from_sleep = true;
        store
            .upsert_queue(&adm_store::StoredQueue {
                queue_id: "sync-docs".into(),
                name: "Sync Docs".into(),
                queue_type: adm_ipc::QueueType::Sync,
                max_concurrent: 2,
                running: true,
                sync_interval_mins: 15,
                retry_interval_secs: 45,
                max_retries: 3,
                schedule: sched,
                completion_action: adm_ipc::QueueCompletionAction::Shutdown,
                completion_command: Some("echo done".into()),
                force_shutdown: true,
                created_at: now,
                updated_at: now,
            })
            .unwrap();

        // Persist Grabber Template and Download Quota Ledger entries.
        store
            .upsert_grabber_template(&adm_ipc::GrabberTemplateDto {
                template_id: "tpl-images".into(),
                name: "All Site Images".into(),
                is_builtin: true,
                config_json: r#"{"include_extensions":["png","jpg"]}"#.into(),
                updated_at: now,
            })
            .unwrap();
        store.record_quota_bytes(100, 1024).unwrap();
        store.record_quota_bytes(100, 2048).unwrap();
        store.record_quota_bytes(105, 4096).unwrap();
        store.record_quota_bytes(50, 9999).unwrap();
        assert_eq!(store.prune_quota_before(100).unwrap(), 1);
    }

    // Reopen SQLite database from disk to prove full persistence across restart.
    {
        let store = TaskStore::open(&db_path).unwrap();
        assert_eq!(
            store.get_task("v10-task").unwrap().unwrap().completion_action,
            adm_ipc::TaskCompletionAction::Shutdown
        );

        let live = store.get_task("v11-live").unwrap().unwrap();
        assert_eq!(live.last_attempt_at, Some(1_700_000_123));
        assert_eq!(live.retry_count, 2);
        assert!(live.ignore_quota);
        assert!(live.force_sync_without_validator);
        assert_eq!(
            live.completion_action,
            adm_ipc::TaskCompletionAction::RevealInFolder
        );
        assert!(live.is_live_recording);
        assert_eq!(live.recorded_duration_secs, 95);
        assert_eq!(
            live.server_last_modified.as_deref(),
            Some("Wed, 21 Oct 2015 07:28:00 GMT")
        );
        assert_eq!(live.server_etag.as_deref(), Some("\"v12-etag\""));

        let q = store.get_queue("sync-docs").unwrap().unwrap();
        assert_eq!(q.queue_type, adm_ipc::QueueType::Sync);
        assert_eq!(q.sync_interval_mins, 15);
        assert_eq!(q.retry_interval_secs, 45);
        assert_eq!(q.max_retries, 3);
        assert!(q.schedule.start_on_startup);
        assert_eq!(q.schedule.one_time_date.as_deref(), Some("2026-12-25"));
        assert!(q.schedule.wake_from_sleep);
        assert_eq!(q.completion_command.as_deref(), Some("echo done"));
        assert!(q.force_shutdown);

        let tpls = store.list_grabber_templates().unwrap();
        assert_eq!(tpls.len(), 5);
        assert!(tpls.iter().any(|t| t.template_id == "tpl-images" && t.is_builtin));
        for preset in [
            "preset-all-images",
            "preset-all-media",
            "preset-all-docs",
            "preset-offline-mirror",
        ] {
            assert!(
                tpls.iter().any(|t| t.template_id == preset && t.is_builtin),
                "missing seeded builtin preset {preset}"
            );
        }

        assert_eq!(store.sum_quota_bytes_since(100).unwrap(), 1024 + 2048 + 4096);
    }

    let _ = std::fs::remove_dir_all(&dir);
}
