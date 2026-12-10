use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::{default_queue_id, unix_now, Result};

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
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub expected_checksum: Option<String>,
    #[serde(default)]
    pub actual_checksum: Option<String>,
    #[serde(default)]
    pub checksum_status: Option<String>,
    #[serde(default)]
    pub post_process_result: Option<String>,
    #[serde(default)]
    pub media_selection_json: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

const SELECT_TASK_COLS: &str =
    "task_id, url, filename, output_path, category, queue_id, queue_order,
     task_kind, status, downloaded_bytes, total_bytes, total_splits,
     max_connections, speed_limit_bps, headers_json, method, post_body_b64,
     referer, description, expected_checksum, actual_checksum, checksum_status,
     post_process_result, media_selection_json, created_at, updated_at";

pub(crate) fn upsert_task_in_conn(conn: &Connection, task: &StoredTask) -> Result<()> {
    let headers_json = serde_json::to_string(&task.headers)?;
    let queue_id = if task.queue_id.trim().is_empty() {
        default_queue_id()
    } else {
        task.queue_id.clone()
    };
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
            referer, description, expected_checksum, actual_checksum, checksum_status,
            post_process_result, media_selection_json, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)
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
            referer=excluded.referer,
            description=excluded.description,
            expected_checksum=excluded.expected_checksum,
            actual_checksum=excluded.actual_checksum,
            checksum_status=excluded.checksum_status,
            post_process_result=excluded.post_process_result,
            media_selection_json=excluded.media_selection_json,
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
            task.referer,
            task.description,
            task.expected_checksum,
            task.actual_checksum,
            task.checksum_status,
            task.post_process_result,
            task.media_selection_json,
            task.created_at,
            task.updated_at,
        ],
    )?;
    Ok(())
}

pub(crate) fn update_progress_in_conn(
    conn: &Connection,
    task_id: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    total_splits: u64,
    status: &str,
) -> Result<()> {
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
            unix_now(),
        ],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_completion_in_conn(
    conn: &Connection,
    task_id: &str,
    filename: &str,
    output_path: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    total_splits: u64,
    status: &str,
) -> Result<()> {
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
            unix_now(),
        ],
    )?;
    Ok(())
}

pub(crate) fn list_tasks_from_conn(conn: &Connection) -> Result<Vec<StoredTask>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_TASK_COLS} FROM tasks ORDER BY queue_order ASC, created_at ASC"
    ))?;
    let rows = stmt.query_map([], row_to_task)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub(crate) fn get_task_from_conn(conn: &Connection, task_id: &str) -> Result<Option<StoredTask>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_TASK_COLS} FROM tasks WHERE task_id = ?1"
    ))?;
    let mut rows = stmt.query_map(params![task_id], row_to_task)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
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
        referer: row.get(17)?,
        description: row.get(18)?,
        expected_checksum: row.get(19)?,
        actual_checksum: row.get(20)?,
        checksum_status: row.get(21)?,
        post_process_result: row.get(22)?,
        media_selection_json: row.get(23)?,
        created_at: row.get(24)?,
        updated_at: row.get(25)?,
    })
}
