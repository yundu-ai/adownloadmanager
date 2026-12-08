pub mod settings;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use thiserror::Error;

pub use settings::{
    default_capture_extensions, default_download_dir, default_excluded_domains, default_user_agent,
    AppSettings,
};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredTask {
    pub task_id: String,
    pub url: String,
    pub filename: String,
    pub output_path: String,
    pub category: String,
    pub task_kind: String, // "file" | "media"
    pub status: String,    // "downloading" | "paused" | "completed" | "failed: ..." | "remuxing"
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub total_splits: u64,
    pub max_connections: usize,
    pub speed_limit_bps: Option<u64>,
    pub headers: HashMap<String, String>,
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
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn default_db_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("ADM").join("adm.db")
    }

    pub fn upsert_task(&self, task: &StoredTask) -> Result<()> {
        let headers_json = serde_json::to_string(&task.headers)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO tasks (
                task_id, url, filename, output_path, category, task_kind, status,
                downloaded_bytes, total_bytes, total_splits, max_connections,
                speed_limit_bps, headers_json, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(task_id) DO UPDATE SET
                url=excluded.url,
                filename=excluded.filename,
                output_path=excluded.output_path,
                category=excluded.category,
                task_kind=excluded.task_kind,
                status=excluded.status,
                downloaded_bytes=excluded.downloaded_bytes,
                total_bytes=excluded.total_bytes,
                total_splits=excluded.total_splits,
                max_connections=excluded.max_connections,
                speed_limit_bps=excluded.speed_limit_bps,
                headers_json=excluded.headers_json,
                updated_at=excluded.updated_at",
            params![
                task.task_id,
                task.url,
                task.filename,
                task.output_path,
                task.category,
                task.task_kind,
                task.status,
                task.downloaded_bytes as i64,
                task.total_bytes.map(|v| v as i64),
                task.total_splits as i64,
                task.max_connections as i64,
                task.speed_limit_bps.map(|v| v as i64),
                headers_json,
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

    pub fn list_tasks(&self) -> Result<Vec<StoredTask>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT task_id, url, filename, output_path, category, task_kind, status,
                    downloaded_bytes, total_bytes, total_splits, max_connections,
                    speed_limit_bps, headers_json, created_at, updated_at
             FROM tasks
             ORDER BY created_at DESC",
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
            "SELECT task_id, url, filename, output_path, category, task_kind, status,
                    downloaded_bytes, total_bytes, total_splits, max_connections,
                    speed_limit_bps, headers_json, created_at, updated_at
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

    /// On daemon startup, mark any previously interrupted `"downloading"` / `"remuxing"` tasks
    /// as `"paused"` so the user can cleanly resume them from their `.adm.json` checkpoints.
    pub fn recover_interrupted_tasks(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute(
            "UPDATE tasks SET status = 'paused', updated_at = ?1
             WHERE status IN ('downloading', 'remuxing')",
            params![unix_now()],
        )?;
        Ok(n)
    }

    pub fn load_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock().unwrap();
        settings::load_settings_from_conn(&conn)
    }

    pub fn save_settings(&self, app_settings: &AppSettings) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        settings::save_settings_to_conn(&conn, app_settings)
    }
}

fn init_schema(conn: &Connection) -> Result<()> {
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
    Ok(())
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredTask> {
    let headers_json: String = row.get(12)?;
    let headers = serde_json::from_str(&headers_json).unwrap_or_default();
    Ok(StoredTask {
        task_id: row.get(0)?,
        url: row.get(1)?,
        filename: row.get(2)?,
        output_path: row.get(3)?,
        category: row.get(4)?,
        task_kind: row.get(5)?,
        status: row.get(6)?,
        downloaded_bytes: row.get::<_, i64>(7)?.max(0) as u64,
        total_bytes: row.get::<_, Option<i64>>(8)?.map(|v| v.max(0) as u64),
        total_splits: row.get::<_, i64>(9)?.max(0) as u64,
        max_connections: row.get::<_, i64>(10)?.max(1) as usize,
        speed_limit_bps: row.get::<_, Option<i64>>(11)?.map(|v| v.max(0) as u64),
        headers,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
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
            task_kind: "file".into(),
            status: "downloading".into(),
            downloaded_bytes: 1024,
            total_bytes: Some(4096),
            total_splits: 2,
            max_connections: 8,
            speed_limit_bps: None,
            headers: HashMap::from([("Referer".into(), "https://example.com".into())]),
            created_at: now,
            updated_at: now,
        };
        assert_eq!(task.category, "Compressed");
        store.upsert_task(&task).unwrap();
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
