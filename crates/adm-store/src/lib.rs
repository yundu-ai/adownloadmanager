pub mod categories;
mod migrations;
pub mod queues;
pub mod settings;

use adm_ipc::CategoryRule;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use thiserror::Error;

pub use categories::{
    default_categories, match_category, normalize_extensions, resolve_category_dir,
};
pub use migrations::CURRENT_SCHEMA_VERSION;
pub use queues::{default_queue_id, StoredQueue, MAIN_QUEUE_NAME};
pub use settings::{
    default_capture_extensions, default_download_dir, default_excluded_domains, default_user_agent,
    AppSettings, HostConnectionRule, SiteLogin,
};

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

fn default_http_method() -> String {
    "GET".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredTask {
    pub task_id: String,
    pub url: String,
    pub filename: String,
    pub output_path: String,
    pub category: String,
    #[serde(default = "default_queue_id")]
    pub queue_id: String,
    #[serde(default)]
    pub queue_order: i64,
    pub task_kind: String, // "file" | "media"
    pub status: String,    // "queued" | "downloading" | "paused" | "completed" | "failed: ..." | "remuxing"
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub total_splits: u64,
    pub max_connections: usize,
    pub speed_limit_bps: Option<u64>,
    pub headers: HashMap<String, String>,
    #[serde(default = "default_http_method")]
    pub method: String,
    #[serde(default)]
    pub post_body_b64: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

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
        let headers_json = serde_json::to_string(&task.headers)?;
        let queue_id = if task.queue_id.trim().is_empty() {
            default_queue_id()
        } else {
            task.queue_id.clone()
        };
        let conn = self.conn.lock().unwrap();
        let method = if task.method.trim().is_empty() {
            "GET"
        } else {
            task.method.trim()
        };
        conn.execute(
            "INSERT INTO tasks (
                task_id, url, filename, output_path, category, queue_id, queue_order,
                task_kind, status, downloaded_bytes, total_bytes, total_splits,
                max_connections, speed_limit_bps, headers_json, method, post_body_b64,
                created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
             ON CONFLICT(task_id) DO UPDATE SET
                url=excluded.url,
                filename=excluded.filename,
                output_path=excluded.output_path,
                category=excluded.category,
                queue_id=excluded.queue_id,
                queue_order=excluded.queue_order,
                task_kind=excluded.task_kind,
                status=excluded.status,
                downloaded_bytes=excluded.downloaded_bytes,
                total_bytes=excluded.total_bytes,
                total_splits=excluded.total_splits,
                max_connections=excluded.max_connections,
                speed_limit_bps=excluded.speed_limit_bps,
                headers_json=excluded.headers_json,
                method=excluded.method,
                post_body_b64=excluded.post_body_b64,
                updated_at=excluded.updated_at",
            params![
                task.task_id,
                task.url,
                task.filename,
                task.output_path,
                task.category,
                queue_id,
                task.queue_order,
                task.task_kind,
                task.status,
                task.downloaded_bytes as i64,
                task.total_bytes.map(|v| v as i64),
                task.total_splits as i64,
                task.max_connections as i64,
                task.speed_limit_bps.map(|v| v as i64),
                headers_json,
                method,
                task.post_body_b64,
                task.created_at,
                task.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_progress(
        &self,
        task_id: &str,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        total_splits: u64,
        status: &str,
    ) -> Result<()> {
        let now = unix_now();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tasks
             SET downloaded_bytes = ?2,
                 total_bytes = COALESCE(?3, total_bytes),
                 total_splits = ?4,
                 status = ?5,
                 updated_at = ?6
             WHERE task_id = ?1",
            params![
                task_id,
                downloaded_bytes as i64,
                total_bytes.map(|v| v as i64),
                total_splits as i64,
                status,
                now,
            ],
        )?;
        Ok(())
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
        let now = unix_now();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tasks
             SET filename = ?2,
                 output_path = ?3,
                 downloaded_bytes = ?4,
                 total_bytes = COALESCE(?5, total_bytes),
                 total_splits = ?6,
                 status = ?7,
                 updated_at = ?8
             WHERE task_id = ?1",
            params![
                task_id,
                filename,
                output_path,
                downloaded_bytes as i64,
                total_bytes.map(|v| v as i64),
                total_splits as i64,
                status,
                now,
            ],
        )?;
        Ok(())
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

    pub fn list_tasks(&self) -> Result<Vec<StoredTask>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT task_id, url, filename, output_path, category, queue_id, queue_order,
                    task_kind, status, downloaded_bytes, total_bytes, total_splits,
                    max_connections, speed_limit_bps, headers_json, method, post_body_b64,
                    created_at, updated_at
             FROM tasks
             ORDER BY queue_order ASC, created_at ASC",
        )?;
        let rows = stmt.query_map([], row_to_task)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_task(&self, task_id: &str) -> Result<Option<StoredTask>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT task_id, url, filename, output_path, category, queue_id, queue_order,
                    task_kind, status, downloaded_bytes, total_bytes, total_splits,
                    max_connections, speed_limit_bps, headers_json, method, post_body_b64,
                    created_at, updated_at
             FROM tasks WHERE task_id = ?1",
        )?;
        let mut rows = stmt.query_map(params![task_id], row_to_task)?;
        match rows.next() {
            Some(r) => Ok(Some(r?)),
            None => Ok(None),
        }
    }

    pub fn delete_task(&self, task_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute("DELETE FROM tasks WHERE task_id = ?1", params![task_id])?;
        Ok(n > 0)
    }

    /// On daemon startup, mark any previously interrupted `"downloading"` / `"remuxing"` /
    /// `"fetching manifest"` tasks as `"paused"` while preserving `"queued"` tasks intact.
    pub fn recover_interrupted_tasks(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute(
            "UPDATE tasks SET status = 'paused', updated_at = ?1
             WHERE status IN ('downloading', 'remuxing', 'fetching manifest')",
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
}

fn open_and_migrate_file(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    migrations::verify_integrity(&conn)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    migrations::run_migrations(&conn)?;
    Ok(conn)
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredTask> {
    let headers_json: String = row.get(14)?;
    let headers = serde_json::from_str(&headers_json).unwrap_or_default();
    let method: String = row
        .get::<_, Option<String>>(15)?
        .unwrap_or_else(default_http_method);
    Ok(StoredTask {
        task_id: row.get(0)?,
        url: row.get(1)?,
        filename: row.get(2)?,
        output_path: row.get(3)?,
        category: row.get(4)?,
        queue_id: row.get(5)?,
        queue_order: row.get(6)?,
        task_kind: row.get(7)?,
        status: row.get(8)?,
        downloaded_bytes: row.get::<_, i64>(9)?.max(0) as u64,
        total_bytes: row.get::<_, Option<i64>>(10)?.map(|v| v.max(0) as u64),
        total_splits: row.get::<_, i64>(11)?.max(0) as u64,
        max_connections: row.get::<_, i64>(12)?.max(1) as usize,
        speed_limit_bps: row.get::<_, Option<i64>>(13)?.map(|v| v.max(0) as u64),
        headers,
        method,
        post_body_b64: row.get(16)?,
        created_at: row.get(17)?,
        updated_at: row.get(18)?,
    })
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
        store.update_progress("t-1", 2048, Some(4096), 3, "downloading").unwrap();

        let recovered = store.recover_interrupted_tasks().unwrap();
        assert_eq!(recovered, 1);

        let loaded = store.get_task("t-1").unwrap().unwrap();
        assert_eq!(loaded.status, "paused");
        assert_eq!(loaded.downloaded_bytes, 2048);
        assert_eq!(loaded.total_splits, 3);
        assert_eq!(loaded.headers.get("Referer").map(String::as_str), Some("https://example.com"));

        assert!(store.delete_task("t-1").unwrap());
        assert!(store.list_tasks().unwrap().is_empty());
    }
}
