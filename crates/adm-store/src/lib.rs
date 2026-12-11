pub mod categories;
pub mod grabber;
mod migrations;
pub mod queues;
pub mod quota;
pub mod settings;
pub mod site_rules;
pub mod tasks;

use adm_ipc::{
    CategoryRule, GrabberProjectStatusDto, GrabberTemplateDto, SiteRule, TaskCompletionAction,
};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use thiserror::Error;

pub use categories::{
    default_categories, match_category, normalize_domain_patterns, normalize_extensions,
    resolve_category_dir,
};
pub use grabber::default_grabber_templates;
pub use migrations::CURRENT_SCHEMA_VERSION;
pub use queues::{default_queue_id, StoredQueue, MAIN_QUEUE_NAME};
pub use settings::{
    default_capture_extensions, default_download_dir, default_excluded_domains, default_user_agent,
    AppSettings, HostConnectionRule, SiteLogin,
};
pub use site_rules::default_site_rules;
pub use tasks::{parse_task_completion_action, task_completion_action_to_str, StoredTask};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("SQLite integrity check failed: {0}")]
    Corrupt(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Thread-safe SQLite task store (mirrors IDM's `idmindex.dll` SQLite3 persistence).
#[derive(Clone)]
pub struct TaskStore {
    conn: Arc<Mutex<Connection>>,
}

impl TaskStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        match open_and_migrate_file(path) {
            Ok(conn) => Ok(Self {
                conn: Arc::new(Mutex::new(conn)),
            }),
            Err(err) if migrations::is_corruption_error(&err) => {
                migrations::backup_corrupt_db(path)?;
                let conn = open_and_migrate_file(path)?;
                Ok(Self {
                    conn: Arc::new(Mutex::new(conn)),
                })
            }
            Err(err) => Err(err),
        }
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        migrations::run_migrations(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn schema_version(&self) -> Result<u32> {
        let conn = self.conn.lock().unwrap();
        migrations::read_schema_version(&conn)
    }

    pub fn default_db_path() -> PathBuf {
        adm_platform::data_dir().join("adm.db")
    }

    pub fn upsert_task(&self, task: &StoredTask) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        tasks::upsert_task_in_conn(&conn, task)
    }

    pub fn update_progress(
        &self,
        task_id: &str,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        total_splits: u64,
        status: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        tasks::update_progress_in_conn(
            &conn,
            task_id,
            downloaded_bytes,
            total_bytes,
            total_splits,
            status,
        )
    }

    pub fn update_live_recording_progress(
        &self,
        task_id: &str,
        downloaded_bytes: u64,
        total_splits: u64,
        status: &str,
        is_live_recording: bool,
        recorded_duration_secs: u64,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        tasks::update_live_recording_progress_in_conn(
            &conn,
            task_id,
            downloaded_bytes,
            total_splits,
            status,
            is_live_recording,
            recorded_duration_secs,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_completion(
        &self,
        task_id: &str,
        filename: &str,
        output_path: &str,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        total_splits: u64,
        status: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        tasks::update_completion_in_conn(
            &conn,
            task_id,
            filename,
            output_path,
            downloaded_bytes,
            total_bytes,
            total_splits,
            status,
        )
    }

    pub fn update_task_speed_limit(&self, task_id: &str, rate_bps: Option<u64>) -> Result<bool> {
        let now = unix_now();
        let conn = self.conn.lock().unwrap();
        let n = conn.execute(
            "UPDATE tasks
             SET speed_limit_bps = ?2,
                 updated_at = ?3
             WHERE task_id = ?1",
            params![task_id, rate_bps.map(|v| v as i64), now],
        )?;
        Ok(n > 0)
    }

    pub fn update_task_completion_action(
        &self,
        task_id: &str,
        action: TaskCompletionAction,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        tasks::update_task_completion_action_in_conn(&conn, task_id, action)
    }

    pub fn list_tasks(&self) -> Result<Vec<StoredTask>> {
        let conn = self.conn.lock().unwrap();
        tasks::list_tasks_from_conn(&conn)
    }

    pub fn get_task(&self, task_id: &str) -> Result<Option<StoredTask>> {
        let conn = self.conn.lock().unwrap();
        tasks::get_task_from_conn(&conn, task_id)
    }

    pub fn delete_task(&self, task_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute("DELETE FROM tasks WHERE task_id = ?1", params![task_id])?;
        Ok(n > 0)
    }

    /// Delete all completed (including `completed (...)`) and skipped tasks without touching unfinished rows.
    pub fn delete_completed_tasks(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute(
            "DELETE FROM tasks WHERE status LIKE 'completed%' OR status = 'skipped'",
            [],
        )?;
        Ok(n)
    }

    /// On daemon startup, mark any previously interrupted active tasks as `"paused"`
    /// while preserving `"queued"` tasks intact.
    pub fn recover_interrupted_tasks(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute(
            "UPDATE tasks SET status = 'paused', updated_at = ?1
             WHERE status IN ('downloading', 'remuxing', 'fetching manifest', 'probing', 'recording')",
            params![unix_now()],
        )?;
        Ok(n)
    }

    pub fn list_queues(&self) -> Result<Vec<StoredQueue>> {
        let conn = self.conn.lock().unwrap();
        queues::list_queues_from_conn(&conn)
    }

    pub fn get_queue(&self, queue_id: &str) -> Result<Option<StoredQueue>> {
        let conn = self.conn.lock().unwrap();
        queues::get_queue_from_conn(&conn, queue_id)
    }

    pub fn upsert_queue(&self, queue: &StoredQueue) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        queues::upsert_queue_in_conn(&conn, queue)
    }

    pub fn delete_queue(&self, queue_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        queues::delete_queue_from_conn(&conn, queue_id)
    }

    pub fn update_task_queue_order(&self, task_id: &str, queue_order: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        queues::update_task_queue_order_in_conn(&conn, task_id, queue_order)
    }

    pub fn update_queue_max_concurrent(
        &self,
        queue_id: &str,
        max_concurrent: usize,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        queues::update_queue_max_concurrent_in_conn(&conn, queue_id, max_concurrent)
    }

    pub fn set_queue_running(&self, queue_id: &str, running: bool) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        queues::set_queue_running_in_conn(&conn, queue_id, running)
    }

    pub fn next_queue_order(&self, queue_id: &str) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        queues::next_queue_order_in_conn(&conn, queue_id)
    }

    pub fn load_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock().unwrap();
        settings::load_settings_from_conn(&conn)
    }

    pub fn load_saved_settings(&self) -> Result<Option<AppSettings>> {
        let conn = self.conn.lock().unwrap();
        settings::load_saved_settings_from_conn(&conn)
    }

    pub fn save_settings(&self, app_settings: &AppSettings) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        settings::save_settings_to_conn(&conn, app_settings)
    }

    pub fn list_categories(&self) -> Result<Vec<CategoryRule>> {
        let conn = self.conn.lock().unwrap();
        categories::list_categories_from_conn(&conn)
    }

    pub fn upsert_category(&self, category: &CategoryRule) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        categories::upsert_category_to_conn(&conn, category)
    }

    pub fn delete_category(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        categories::delete_category_from_conn(&conn, id)
    }

    pub fn load_site_rules(&self) -> Result<(u64, Vec<SiteRule>)> {
        let conn = self.conn.lock().unwrap();
        site_rules::load_site_rules_from_conn(&conn)
    }

    pub fn save_site_rules(&self, rules: &[SiteRule]) -> Result<u64> {
        let conn = self.conn.lock().unwrap();
        site_rules::save_site_rules_to_conn(&conn, rules)
    }

    pub fn list_grabber_projects(&self) -> Result<Vec<GrabberProjectStatusDto>> {
        let conn = self.conn.lock().unwrap();
        grabber::list_grabber_projects_from_conn(&conn)
    }

    pub fn upsert_grabber_project(&self, project: &GrabberProjectStatusDto) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        grabber::upsert_grabber_project_in_conn(&conn, project)
    }

    pub fn delete_grabber_project(&self, project_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        grabber::delete_grabber_project_from_conn(&conn, project_id)
    }

    pub fn list_grabber_templates(&self) -> Result<Vec<GrabberTemplateDto>> {
        let conn = self.conn.lock().unwrap();
        grabber::list_grabber_templates_from_conn(&conn)
    }

    pub fn upsert_grabber_template(&self, template: &GrabberTemplateDto) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        grabber::upsert_grabber_template_in_conn(&conn, template)
    }

    pub fn delete_grabber_template(&self, template_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        grabber::delete_grabber_template_from_conn(&conn, template_id)
    }

    pub fn record_quota_bytes(&self, bucket_minute: i64, bytes: u64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        quota::record_quota_bytes_in_conn(&conn, bucket_minute, bytes)
    }

    pub fn sum_quota_bytes_since(&self, min_bucket_minute: i64) -> Result<u64> {
        let conn = self.conn.lock().unwrap();
        quota::sum_quota_bytes_since_in_conn(&conn, min_bucket_minute)
    }

    pub fn sum_quota_bytes_in_range(&self, min_bucket: i64, max_bucket: i64) -> Result<u64> {
        let conn = self.conn.lock().unwrap();
        quota::sum_quota_bytes_in_range_in_conn(&conn, min_bucket, max_bucket)
    }

    pub fn list_quota_buckets_in_range(&self, min_bucket: i64, max_bucket: i64) -> Result<Vec<(i64, u64)>> {
        let conn = self.conn.lock().unwrap();
        quota::list_quota_buckets_in_range_in_conn(&conn, min_bucket, max_bucket)
    }

    pub fn prune_quota_before(&self, min_bucket_minute: i64) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        quota::prune_quota_before_in_conn(&conn, min_bucket_minute)
    }

    pub fn prune_quota_in_range(&self, low_inclusive: i64, high_exclusive: i64) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        quota::prune_quota_in_range_in_conn(&conn, low_inclusive, high_exclusive)
    }
}

fn open_and_migrate_file(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    migrations::verify_integrity(&conn)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    migrations::run_migrations(&conn)?;
    Ok(conn)
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Classify a filename into an IDM-style download category.
pub fn classify_category(filename: &str, task_kind: &str) -> String {
    if task_kind == "media" {
        return "Video".to_string();
    }
    let ext = filename
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "ts" | "m4v" => "Video",
        "mp3" | "flac" | "wav" | "aac" | "m4a" | "ogg" | "opus" => "Music",
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" => "Compressed",
        "exe" | "msi" | "dmg" | "apk" | "deb" | "rpm" => "Programs",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "epub" => "Documents",
        _ => "General",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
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

        // Verify delete_completed_tasks removes only completed/skipped rows.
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
}
