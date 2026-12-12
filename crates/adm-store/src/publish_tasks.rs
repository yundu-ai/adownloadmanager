use adm_ipc::{
    PublishAdapterKind, PublishContentKind, PublishPlatform, PublishTaskDto, PublishTaskStatus,
};
use rusqlite::{params, Connection};

use crate::{unix_now, Result};

pub(crate) fn init_publish_tasks_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS publish_tasks (
            id TEXT PRIMARY KEY,
            platform TEXT NOT NULL,
            account_id TEXT NOT NULL,
            adapter_kind TEXT NOT NULL,
            content_kind TEXT NOT NULL DEFAULT 'video',
            source_task_id TEXT,
            media_files_json TEXT NOT NULL DEFAULT '[]',
            cover_path TEXT,
            title TEXT NOT NULL,
            metadata_json TEXT NOT NULL DEFAULT '{}',
            status TEXT NOT NULL DEFAULT 'draft',
            progress_percent INTEGER NOT NULL DEFAULT 0,
            uploaded_bytes INTEGER NOT NULL DEFAULT 0,
            total_bytes INTEGER,
            remote_id TEXT,
            remote_url TEXT,
            error_message TEXT,
            logs_tail TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            published_at INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_publish_tasks_created ON publish_tasks(created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_publish_tasks_account ON publish_tasks(account_id);",
    )?;
    Ok(())
}

const SELECT_PUBLISH_TASK_COLS: &str =
    "pt.id, pt.platform, pt.account_id, COALESCE(pa.alias, ''), pt.adapter_kind,
     pt.content_kind, pt.source_task_id, pt.media_files_json, pt.cover_path,
     pt.title, pt.metadata_json, pt.status, pt.progress_percent, pt.uploaded_bytes,
     pt.total_bytes, pt.remote_id, pt.remote_url, pt.error_message, pt.logs_tail,
     pt.created_at, pt.updated_at, pt.published_at";

fn row_to_publish_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<PublishTaskDto> {
    let platform_raw: String = row.get(1)?;
    let adapter_raw: String = row.get(4)?;
    let content_raw: String = row.get(5)?;
    let media_files_json: String = row.get(7)?;
    let metadata_json: String = row.get(10)?;
    let status_raw: String = row.get(11)?;
    Ok(PublishTaskDto {
        id: row.get(0)?,
        platform: PublishPlatform::parse(&platform_raw).unwrap_or(PublishPlatform::Bilibili),
        account_id: row.get(2)?,
        account_alias: row.get(3)?,
        adapter_kind: PublishAdapterKind::parse(&adapter_raw).unwrap_or(PublishAdapterKind::Biliup),
        content_kind: PublishContentKind::parse(&content_raw),
        source_task_id: row.get(6)?,
        media_files: serde_json::from_str(&media_files_json).unwrap_or_default(),
        cover_path: row.get(8)?,
        title: row.get(9)?,
        metadata: serde_json::from_str(&metadata_json).unwrap_or_default(),
        status: PublishTaskStatus::parse(&status_raw),
        progress_percent: row.get::<_, i64>(12)?.clamp(0, 100) as u8,
        uploaded_bytes: row.get::<_, i64>(13)?.max(0) as u64,
        total_bytes: row.get::<_, Option<i64>>(14)?.map(|v| v.max(0) as u64),
        remote_id: row.get(15)?,
        remote_url: row.get(16)?,
        error_message: row.get(17)?,
        logs_tail: row.get(18)?,
        created_at: row.get(19)?,
        updated_at: row.get(20)?,
        published_at: row.get(21)?,
    })
}

pub(crate) fn list_publish_tasks_from_conn(conn: &Connection) -> Result<Vec<PublishTaskDto>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_PUBLISH_TASK_COLS}
         FROM publish_tasks pt
         LEFT JOIN publish_accounts pa ON pa.id = pt.account_id
         ORDER BY pt.created_at DESC"
    ))?;
    let rows = stmt.query_map([], row_to_publish_task)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub(crate) fn get_publish_task_from_conn(
    conn: &Connection,
    task_id: &str,
) -> Result<Option<PublishTaskDto>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_PUBLISH_TASK_COLS}
         FROM publish_tasks pt
         LEFT JOIN publish_accounts pa ON pa.id = pt.account_id
         WHERE pt.id = ?1"
    ))?;
    let mut rows = stmt.query_map(params![task_id], row_to_publish_task)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub(crate) fn upsert_publish_task_in_conn(conn: &Connection, task: &PublishTaskDto) -> Result<()> {
    let media_files_json = serde_json::to_string(&task.media_files)?;
    let metadata_json = serde_json::to_string(&task.metadata)?;
    conn.execute(
        "INSERT INTO publish_tasks (
            id, platform, account_id, adapter_kind, content_kind, source_task_id,
            media_files_json, cover_path, title, metadata_json, status,
            progress_percent, uploaded_bytes, total_bytes, remote_id, remote_url,
            error_message, logs_tail, created_at, updated_at, published_at
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
            ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21
        )
        ON CONFLICT(id) DO UPDATE SET
            adapter_kind=excluded.adapter_kind,
            media_files_json=excluded.media_files_json,
            cover_path=excluded.cover_path,
            title=excluded.title,
            metadata_json=excluded.metadata_json,
            status=excluded.status,
            progress_percent=excluded.progress_percent,
            uploaded_bytes=excluded.uploaded_bytes,
            total_bytes=excluded.total_bytes,
            remote_id=excluded.remote_id,
            remote_url=excluded.remote_url,
            error_message=excluded.error_message,
            logs_tail=excluded.logs_tail,
            updated_at=excluded.updated_at,
            published_at=excluded.published_at",
        params![
            task.id,
            task.platform.as_str(),
            task.account_id,
            task.adapter_kind.as_str(),
            task.content_kind.as_str(),
            task.source_task_id,
            media_files_json,
            task.cover_path,
            task.title,
            metadata_json,
            task.status.as_str(),
            task.progress_percent as i64,
            task.uploaded_bytes as i64,
            task.total_bytes.map(|v| v as i64),
            task.remote_id,
            task.remote_url,
            task.error_message,
            task.logs_tail,
            task.created_at,
            task.updated_at,
            task.published_at,
        ],
    )?;
    Ok(())
}

pub(crate) fn delete_publish_task_from_conn(conn: &Connection, task_id: &str) -> Result<bool> {
    let n = conn.execute("DELETE FROM publish_tasks WHERE id = ?1", params![task_id])?;
    Ok(n > 0)
}

/// On daemon startup, transition any interrupted `queued`/`uploading` Publish Tasks to `failed`
/// so users can safely inspect and retry them without duplicate uploads.
pub(crate) fn recover_interrupted_publish_tasks_in_conn(conn: &Connection) -> Result<usize> {
    let n = conn.execute(
        "UPDATE publish_tasks
         SET status = 'failed',
             error_message = COALESCE(error_message, 'interrupted by daemon restart'),
             updated_at = ?1
         WHERE status IN ('queued', 'uploading')",
        params![unix_now()],
    )?;
    Ok(n)
}
