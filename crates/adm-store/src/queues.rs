use adm_ipc::{DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, MAIN_QUEUE_ID};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::{unix_now, Result};

pub const MAIN_QUEUE_NAME: &str = "Main Queue";

pub fn default_queue_id() -> String {
    MAIN_QUEUE_ID.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredQueue {
    pub queue_id: String,
    pub name: String,
    pub max_concurrent: usize,
    pub running: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

pub(crate) fn init_queues_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS queues (
            queue_id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            max_concurrent INTEGER NOT NULL DEFAULT 4,
            running INTEGER NOT NULL DEFAULT 1,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );",
    )?;
    let now = unix_now();
    conn.execute(
        "INSERT OR IGNORE INTO queues (queue_id, name, max_concurrent, running, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4, ?4)",
        params![
            MAIN_QUEUE_ID,
            MAIN_QUEUE_NAME,
            DEFAULT_MAIN_QUEUE_MAX_CONCURRENT as i64,
            now
        ],
    )?;
    Ok(())
}

pub(crate) fn list_queues_from_conn(conn: &Connection) -> Result<Vec<StoredQueue>> {
    let mut stmt = conn.prepare(
        "SELECT queue_id, name, max_concurrent, running, created_at, updated_at
         FROM queues
         ORDER BY CASE WHEN queue_id = ?1 THEN 0 ELSE 1 END, created_at ASC, queue_id ASC",
    )?;
    let rows = stmt.query_map(params![MAIN_QUEUE_ID], row_to_queue)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub(crate) fn get_queue_from_conn(
    conn: &Connection,
    queue_id: &str,
) -> Result<Option<StoredQueue>> {
    let mut stmt = conn.prepare(
        "SELECT queue_id, name, max_concurrent, running, created_at, updated_at
         FROM queues WHERE queue_id = ?1",
    )?;
    let mut rows = stmt.query_map(params![queue_id], row_to_queue)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub(crate) fn upsert_queue_in_conn(conn: &Connection, queue: &StoredQueue) -> Result<()> {
    conn.execute(
        "INSERT INTO queues (queue_id, name, max_concurrent, running, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(queue_id) DO UPDATE SET
            name = excluded.name,
            max_concurrent = excluded.max_concurrent,
            running = excluded.running,
            updated_at = excluded.updated_at",
        params![
            queue.queue_id,
            queue.name,
            queue.max_concurrent.max(1) as i64,
            if queue.running { 1i64 } else { 0i64 },
            queue.created_at,
            queue.updated_at,
        ],
    )?;
    Ok(())
}

pub(crate) fn update_queue_max_concurrent_in_conn(
    conn: &Connection,
    queue_id: &str,
    max_concurrent: usize,
) -> Result<bool> {
    let n = conn.execute(
        "UPDATE queues SET max_concurrent = ?2, updated_at = ?3 WHERE queue_id = ?1",
        params![queue_id, max_concurrent.max(1) as i64, unix_now()],
    )?;
    Ok(n > 0)
}

pub(crate) fn set_queue_running_in_conn(
    conn: &Connection,
    queue_id: &str,
    running: bool,
) -> Result<bool> {
    let n = conn.execute(
        "UPDATE queues SET running = ?2, updated_at = ?3 WHERE queue_id = ?1",
        params![queue_id, if running { 1i64 } else { 0i64 }, unix_now()],
    )?;
    Ok(n > 0)
}

pub(crate) fn next_queue_order_in_conn(conn: &Connection, queue_id: &str) -> Result<i64> {
    let max_order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(queue_order), 0) FROM tasks WHERE queue_id = ?1",
        params![queue_id],
        |row| row.get(0),
    )?;
    Ok(max_order + 1)
}

fn row_to_queue(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredQueue> {
    Ok(StoredQueue {
        queue_id: row.get(0)?,
        name: row.get(1)?,
        max_concurrent: row.get::<_, i64>(2)?.max(1) as usize,
        running: row.get::<_, i64>(3)? != 0,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}
