use adm_ipc::TaskCompletionAction;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::{clamp_u64_to_i64, default_queue_id, unix_now, Result};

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
    #[serde(default)]
    pub last_attempt_at: Option<i64>,
    #[serde(default)]
    pub retry_count: u32,
    #[serde(default)]
    pub ignore_quota: bool,
    #[serde(default)]
    pub force_sync_without_validator: bool,
    #[serde(default)]
    pub completion_action: TaskCompletionAction,
    #[serde(default)]
    pub is_live_recording: bool,
    #[serde(default)]
    pub recorded_duration_secs: u64,
    #[serde(default)]
    pub server_last_modified: Option<String>,
    #[serde(default)]
    pub server_etag: Option<String>,
    #[serde(default)]
    pub subtitle_attachments_json: Option<String>,
    #[serde(default)]
    pub open_publish_draft_on_complete: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

const SELECT_TASK_COLS: &str =
    "task_id, url, filename, output_path, category, queue_id, queue_order,
     task_kind, status, downloaded_bytes, total_bytes, total_splits,
     max_connections, speed_limit_bps, headers_json, method, post_body_b64,
     referer, description, expected_checksum, actual_checksum, checksum_status,
     post_process_result, media_selection_json,
     last_attempt_at, retry_count, ignore_quota, force_sync_without_validator,
     completion_action, is_live_recording, recorded_duration_secs, server_last_modified,
     server_etag, subtitle_attachments_json, open_publish_draft_on_complete, created_at, updated_at";

pub fn task_completion_action_to_str(action: TaskCompletionAction) -> &'static str {
    match action {
        TaskCompletionAction::None => "none",
        TaskCompletionAction::OpenFile => "open_file",
        TaskCompletionAction::RevealInFolder => "reveal_in_folder",
        TaskCompletionAction::ExitApp => "exit_app",
        TaskCompletionAction::Sleep => "sleep",
        TaskCompletionAction::Shutdown => "shutdown",
    }
}

pub fn parse_task_completion_action(raw: &str) -> TaskCompletionAction {
    match raw.trim().to_ascii_lowercase().as_str() {
        "open_file" => TaskCompletionAction::OpenFile,
        "reveal_in_folder" => TaskCompletionAction::RevealInFolder,
        "exit_app" => TaskCompletionAction::ExitApp,
        "sleep" => TaskCompletionAction::Sleep,
        "shutdown" => TaskCompletionAction::Shutdown,
        _ => TaskCompletionAction::None,
    }
}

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
    let completion_action = task_completion_action_to_str(task.completion_action);
    let mut stmt = conn.prepare_cached(
        "INSERT INTO tasks (
            task_id, url, filename, output_path, category, queue_id, queue_order,
            task_kind, status, downloaded_bytes, total_bytes, total_splits,
            max_connections, speed_limit_bps, headers_json, method, post_body_b64,
            referer, description, expected_checksum, actual_checksum, checksum_status,
            post_process_result, media_selection_json,
            last_attempt_at, retry_count, ignore_quota, force_sync_without_validator,
            completion_action, is_live_recording, recorded_duration_secs, server_last_modified,
            server_etag, subtitle_attachments_json, open_publish_draft_on_complete, created_at, updated_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
            ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37
         )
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
            last_attempt_at=excluded.last_attempt_at,
            retry_count=excluded.retry_count,
            ignore_quota=excluded.ignore_quota,
            force_sync_without_validator=excluded.force_sync_without_validator,
            completion_action=excluded.completion_action,
            is_live_recording=excluded.is_live_recording,
            recorded_duration_secs=excluded.recorded_duration_secs,
            server_last_modified=excluded.server_last_modified,
            server_etag=excluded.server_etag,
            subtitle_attachments_json=excluded.subtitle_attachments_json,
            open_publish_draft_on_complete=excluded.open_publish_draft_on_complete,
            updated_at=excluded.updated_at",
    )?;
    stmt.execute(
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
            clamp_u64_to_i64(task.downloaded_bytes),
            task.total_bytes.map(clamp_u64_to_i64),
            clamp_u64_to_i64(task.total_splits),
            task.max_connections as i64,
            task.speed_limit_bps.map(clamp_u64_to_i64),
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
            task.last_attempt_at,
            task.retry_count as i64,
            if task.ignore_quota { 1i64 } else { 0i64 },
            if task.force_sync_without_validator {
                1i64
            } else {
                0i64
            },
            completion_action,
            if task.is_live_recording { 1i64 } else { 0i64 },
            clamp_u64_to_i64(task.recorded_duration_secs),
            task.server_last_modified,
            task.server_etag,
            task.subtitle_attachments_json,
            if task.open_publish_draft_on_complete { 1i64 } else { 0i64 },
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
    let mut stmt = conn.prepare_cached(
        "UPDATE tasks
         SET downloaded_bytes = ?2,
             total_bytes = COALESCE(?3, total_bytes),
             total_splits = ?4,
             status = ?5,
             updated_at = ?6
         WHERE task_id = ?1",
    )?;
    stmt.execute(params![
        task_id,
        clamp_u64_to_i64(downloaded_bytes),
        total_bytes.map(clamp_u64_to_i64),
        clamp_u64_to_i64(total_splits),
        status,
        unix_now(),
    ])?;
    Ok(())
}

pub(crate) fn update_live_recording_progress_in_conn(
    conn: &Connection,
    task_id: &str,
    downloaded_bytes: u64,
    total_splits: u64,
    status: &str,
    is_live_recording: bool,
    recorded_duration_secs: u64,
) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "UPDATE tasks
         SET downloaded_bytes = ?2,
             total_splits = ?3,
             status = ?4,
             is_live_recording = ?5,
             recorded_duration_secs = ?6,
             updated_at = ?7
         WHERE task_id = ?1",
    )?;
    stmt.execute(params![
        task_id,
        clamp_u64_to_i64(downloaded_bytes),
        clamp_u64_to_i64(total_splits),
        status,
        if is_live_recording { 1i64 } else { 0i64 },
        clamp_u64_to_i64(recorded_duration_secs),
        unix_now(),
    ])?;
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
    let mut stmt = conn.prepare_cached(
        "UPDATE tasks
         SET filename = ?2,
             output_path = ?3,
             downloaded_bytes = ?4,
             total_bytes = COALESCE(?5, total_bytes),
             total_splits = ?6,
             status = ?7,
             updated_at = ?8
         WHERE task_id = ?1",
    )?;
    stmt.execute(params![
        task_id,
        filename,
        output_path,
        clamp_u64_to_i64(downloaded_bytes),
        total_bytes.map(clamp_u64_to_i64),
        clamp_u64_to_i64(total_splits),
        status,
        unix_now(),
    ])?;
    Ok(())
}

pub(crate) fn update_task_completion_action_in_conn(
    conn: &Connection,
    task_id: &str,
    action: TaskCompletionAction,
) -> Result<bool> {
    let mut stmt = conn.prepare_cached(
        "UPDATE tasks
         SET completion_action = ?2,
             updated_at = ?3
         WHERE task_id = ?1",
    )?;
    let n = stmt.execute(params![
        task_id,
        task_completion_action_to_str(action),
        unix_now()
    ])?;
    Ok(n > 0)
}

pub(crate) fn delete_tasks_batch_in_conn(
    conn: &mut Connection,
    task_ids: &[String],
) -> Result<usize> {
    if task_ids.is_empty() {
        return Ok(0);
    }
    let tx = conn.transaction()?;
    let mut deleted = 0usize;
    {
        let mut stmt = tx.prepare_cached("DELETE FROM tasks WHERE task_id = ?1")?;
        for task_id in task_ids {
            deleted += stmt.execute(params![task_id])?;
        }
    }
    tx.commit()?;
    Ok(deleted)
}

pub(crate) fn list_tasks_from_conn(conn: &Connection) -> Result<Vec<StoredTask>> {
    let mut stmt = conn.prepare_cached(&format!(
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
    let mut stmt = conn.prepare_cached(&format!(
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
    let completion_raw: Option<String> = row.get(28)?;
    let completion_action = completion_raw
        .as_deref()
        .map(parse_task_completion_action)
        .unwrap_or_default();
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
        last_attempt_at: row.get(24)?,
        retry_count: row.get::<_, i64>(25)?.max(0) as u32,
        ignore_quota: row.get::<_, i64>(26)? != 0,
        force_sync_without_validator: row.get::<_, i64>(27)? != 0,
        completion_action,
        is_live_recording: row.get::<_, i64>(29)? != 0,
        recorded_duration_secs: row.get::<_, i64>(30)?.max(0) as u64,
        server_last_modified: row.get(31)?,
        server_etag: row.get(32)?,
        subtitle_attachments_json: row.get(33)?,
        open_publish_draft_on_complete: row.get::<_, i64>(34)? != 0,
        created_at: row.get(35)?,
        updated_at: row.get(36)?,
    })
}
