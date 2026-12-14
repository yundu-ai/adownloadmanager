use rusqlite::{Connection, ErrorCode};
use std::path::{Path, PathBuf};

use crate::{
    categories, grabber, plugins, publish, publish_tasks, queues, quota, settings, site_rules,
    Result, StoreError,
};

/// Monotonically increasing SQLite schema version stored in `PRAGMA user_version`.
pub const CURRENT_SCHEMA_VERSION: u32 = 17;

pub(crate) fn read_schema_version(conn: &Connection) -> Result<u32> {
    let ver: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok(ver.max(0) as u32)
}

pub(crate) fn run_migrations(conn: &Connection) -> Result<()> {
    let mut version = read_schema_version(conn)?;

    if version < 1 {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tasks (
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
            CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
            CREATE INDEX IF NOT EXISTS idx_tasks_created ON tasks(created_at DESC);",
        )?;
        settings::init_settings_table(conn)?;
        conn.pragma_update(None, "user_version", 1u32)?;
        version = 1;
    }

    if version < 2 {
        categories::init_categories_table(conn)?;
        conn.pragma_update(None, "user_version", 2u32)?;
        version = 2;
    }

    if version < 3 {
        ensure_column(conn, "tasks", "method", "TEXT NOT NULL DEFAULT 'GET'")?;
        ensure_column(conn, "tasks", "post_body_b64", "TEXT")?;
        conn.pragma_update(None, "user_version", 3u32)?;
        version = 3;
    }

    if version < 4 {
        queues::init_queues_table(conn)?;
        ensure_column(conn, "tasks", "queue_id", "TEXT NOT NULL DEFAULT 'main'")?;
        ensure_column(conn, "tasks", "queue_order", "INTEGER NOT NULL DEFAULT 0")?;
        conn.execute_batch(
            "UPDATE tasks SET queue_order = rowid WHERE queue_order = 0;
             CREATE INDEX IF NOT EXISTS idx_tasks_queue ON tasks(queue_id, queue_order ASC, created_at ASC);",
        )?;
        conn.pragma_update(None, "user_version", 4u32)?;
        version = 4;
    }

    if version < 5 {
        ensure_column(conn, "tasks", "referer", "TEXT")?;
        ensure_column(conn, "tasks", "description", "TEXT")?;
        conn.pragma_update(None, "user_version", 5u32)?;
        version = 5;
    }

    if version < 6 {
        ensure_column(conn, "tasks", "expected_checksum", "TEXT")?;
        ensure_column(conn, "tasks", "actual_checksum", "TEXT")?;
        ensure_column(conn, "tasks", "checksum_status", "TEXT")?;
        ensure_column(conn, "tasks", "post_process_result", "TEXT")?;
        conn.pragma_update(None, "user_version", 6u32)?;
        version = 6;
    }

    if version < 7 {
        ensure_column(conn, "tasks", "media_selection_json", "TEXT")?;
        conn.pragma_update(None, "user_version", 7u32)?;
        version = 7;
    }

    if version < 8 {
        site_rules::init_site_rules_table(conn)?;
        conn.pragma_update(None, "user_version", 8u32)?;
        version = 8;
    }

    if version < 9 {
        ensure_column(conn, "queues", "schedule_json", "TEXT")?;
        ensure_column(
            conn,
            "queues",
            "completion_action",
            "TEXT NOT NULL DEFAULT 'none'",
        )?;
        conn.pragma_update(None, "user_version", 9u32)?;
        version = 9;
    }

    if version < 10 {
        grabber::init_grabber_table(conn)?;
        conn.pragma_update(None, "user_version", 10u32)?;
        version = 10;
    }

    if version < 11 {
        ensure_column(conn, "tasks", "last_attempt_at", "INTEGER")?;
        ensure_column(conn, "tasks", "retry_count", "INTEGER NOT NULL DEFAULT 0")?;
        ensure_column(conn, "tasks", "ignore_quota", "INTEGER NOT NULL DEFAULT 0")?;
        ensure_column(
            conn,
            "tasks",
            "force_sync_without_validator",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        ensure_column(
            conn,
            "tasks",
            "completion_action",
            "TEXT NOT NULL DEFAULT 'none'",
        )?;
        ensure_column(
            conn,
            "tasks",
            "is_live_recording",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        ensure_column(
            conn,
            "tasks",
            "recorded_duration_secs",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        ensure_column(conn, "tasks", "server_last_modified", "TEXT")?;

        ensure_column(
            conn,
            "queues",
            "queue_type",
            "TEXT NOT NULL DEFAULT 'download'",
        )?;
        ensure_column(
            conn,
            "queues",
            "sync_interval_mins",
            "INTEGER NOT NULL DEFAULT 60",
        )?;
        ensure_column(
            conn,
            "queues",
            "start_on_startup",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        ensure_column(conn, "queues", "one_time_date", "TEXT")?;
        ensure_column(
            conn,
            "queues",
            "retry_interval_secs",
            "INTEGER NOT NULL DEFAULT 30",
        )?;
        ensure_column(conn, "queues", "max_retries", "INTEGER NOT NULL DEFAULT 5")?;
        ensure_column(conn, "queues", "completion_command", "TEXT")?;
        ensure_column(
            conn,
            "queues",
            "force_shutdown",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        ensure_column(
            conn,
            "queues",
            "wake_from_sleep",
            "INTEGER NOT NULL DEFAULT 0",
        )?;

        ensure_column(
            conn,
            "categories",
            "domain_patterns_json",
            "TEXT NOT NULL DEFAULT '[]'",
        )?;
        ensure_column(
            conn,
            "grabber_projects",
            "config_ext_json",
            "TEXT NOT NULL DEFAULT '{}'",
        )?;

        grabber::init_grabber_templates_table(conn)?;
        quota::init_quota_table(conn)?;

        conn.pragma_update(None, "user_version", 11u32)?;
        version = 11;
    }

    if version < 12 {
        ensure_column(conn, "tasks", "server_etag", "TEXT")?;
        conn.pragma_update(None, "user_version", 12u32)?;
        version = 12;
    }

    if version < 13 {
        grabber::seed_builtin_grabber_templates(conn)?;
        conn.pragma_update(None, "user_version", 13u32)?;
        version = 13;
    }

    if version < 14 {
        ensure_column(conn, "tasks", "subtitle_attachments_json", "TEXT")?;
        site_rules::ensure_builtin_subtitle_site_rules(conn)?;
        conn.pragma_update(None, "user_version", 14u32)?;
        version = 14;
    }

    if version < 15 {
        publish::init_publish_accounts_table(conn)?;
        conn.pragma_update(None, "user_version", 15u32)?;
        version = 15;
    }

    if version < 16 {
        publish_tasks::init_publish_tasks_table(conn)?;
        ensure_column(
            conn,
            "tasks",
            "open_publish_draft_on_complete",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        conn.pragma_update(None, "user_version", 16u32)?;
        version = 16;
    }

    if version < 17 {
        plugins::init_plugins_table(conn)?;
        conn.pragma_update(None, "user_version", 17u32)?;
        version = 17;
    }

    let _ = version;
    Ok(())
}

fn ensure_column(conn: &Connection, table: &str, column: &str, col_def: &str) -> Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let existing: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if !existing.iter().any(|c| c.eq_ignore_ascii_case(column)) {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {col_def}"),
            [],
        )?;
    }
    Ok(())
}

pub(crate) fn verify_integrity(conn: &Connection) -> Result<()> {
    let status: String = conn.pragma_query_value(None, "quick_check", |row| row.get(0))?;
    if !status.eq_ignore_ascii_case("ok") {
        return Err(StoreError::Corrupt(status));
    }
    Ok(())
}

pub(crate) fn is_corruption_error(err: &StoreError) -> bool {
    match err {
        StoreError::Corrupt(_) => true,
        StoreError::Sqlite(rusqlite::Error::SqliteFailure(inner, _)) => matches!(
            inner.code,
            ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt
        ),
        _ => false,
    }
}

pub(crate) fn backup_corrupt_db(path: &Path) -> std::io::Result<PathBuf> {
    let mut bak_name = path.as_os_str().to_os_string();
    bak_name.push(".bak");
    let bak_path = PathBuf::from(bak_name);
    if bak_path.exists() {
        let _ = std::fs::remove_file(&bak_path);
    }
    if path.exists() {
        std::fs::rename(path, &bak_path)?;
    }
    for suffix in ["-wal", "-shm"] {
        let mut side = path.as_os_str().to_os_string();
        side.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(side));
    }
    Ok(bak_path)
}
