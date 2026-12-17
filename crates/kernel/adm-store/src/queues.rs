use adm_ipc::{
    default_max_retries, default_retry_interval_secs, default_sync_interval_mins,
    QueueCompletionAction, QueueScheduleDto, QueueType, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT,
    MAIN_QUEUE_ID,
};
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
    #[serde(default)]
    pub queue_type: QueueType,
    pub max_concurrent: usize,
    pub running: bool,
    #[serde(default = "default_sync_interval_mins")]
    pub sync_interval_mins: u32,
    #[serde(default = "default_retry_interval_secs")]
    pub retry_interval_secs: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default)]
    pub schedule: QueueScheduleDto,
    #[serde(default)]
    pub completion_action: QueueCompletionAction,
    #[serde(default)]
    pub completion_command: Option<String>,
    #[serde(default)]
    pub force_shutdown: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

const SELECT_QUEUE_COLS: &str =
    "queue_id, name, queue_type, max_concurrent, running, sync_interval_mins,
     start_on_startup, one_time_date, retry_interval_secs, max_retries,
     schedule_json, completion_action, completion_command, force_shutdown,
     wake_from_sleep, created_at, updated_at";

pub(crate) fn init_queues_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS queues (
            queue_id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            max_concurrent INTEGER NOT NULL DEFAULT 4,
            running INTEGER NOT NULL DEFAULT 1,
            schedule_json TEXT,
            completion_action TEXT NOT NULL DEFAULT 'none',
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
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_QUEUE_COLS}
         FROM queues
         ORDER BY CASE WHEN queue_id = ?1 THEN 0 ELSE 1 END, created_at ASC, queue_id ASC"
    ))?;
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
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_QUEUE_COLS} FROM queues WHERE queue_id = ?1"
    ))?;
    let mut rows = stmt.query_map(params![queue_id], row_to_queue)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub(crate) fn upsert_queue_in_conn(conn: &Connection, queue: &StoredQueue) -> Result<()> {
    let sched_json = serde_json::to_string(&queue.schedule)?;
    let action_str = completion_action_to_str(queue.completion_action);
    let queue_type_str = queue_type_to_str(queue.queue_type);
    conn.execute(
        "INSERT INTO queues (
            queue_id, name, queue_type, max_concurrent, running, sync_interval_mins,
            start_on_startup, one_time_date, retry_interval_secs, max_retries,
            schedule_json, completion_action, completion_command, force_shutdown,
            wake_from_sleep, created_at, updated_at
         )
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
         ON CONFLICT(queue_id) DO UPDATE SET
            name = excluded.name,
            queue_type = excluded.queue_type,
            max_concurrent = excluded.max_concurrent,
            running = excluded.running,
            sync_interval_mins = excluded.sync_interval_mins,
            start_on_startup = excluded.start_on_startup,
            one_time_date = excluded.one_time_date,
            retry_interval_secs = excluded.retry_interval_secs,
            max_retries = excluded.max_retries,
            schedule_json = excluded.schedule_json,
            completion_action = excluded.completion_action,
            completion_command = excluded.completion_command,
            force_shutdown = excluded.force_shutdown,
            wake_from_sleep = excluded.wake_from_sleep,
            updated_at = excluded.updated_at",
        params![
            queue.queue_id,
            queue.name,
            queue_type_str,
            queue.max_concurrent.max(1) as i64,
            if queue.running { 1i64 } else { 0i64 },
            queue.sync_interval_mins.max(1) as i64,
            if queue.schedule.start_on_startup {
                1i64
            } else {
                0i64
            },
            queue.schedule.one_time_date,
            queue.retry_interval_secs as i64,
            queue.max_retries as i64,
            sched_json,
            action_str,
            queue.completion_command,
            if queue.force_shutdown { 1i64 } else { 0i64 },
            if queue.schedule.wake_from_sleep {
                1i64
            } else {
                0i64
            },
            queue.created_at,
            queue.updated_at,
        ],
    )?;
    Ok(())
}

pub(crate) fn delete_queue_from_conn(conn: &Connection, queue_id: &str) -> Result<bool> {
    if queue_id == MAIN_QUEUE_ID {
        return Ok(false);
    }
    conn.execute(
        "UPDATE tasks SET queue_id = ?2, updated_at = ?3 WHERE queue_id = ?1",
        params![queue_id, MAIN_QUEUE_ID, unix_now()],
    )?;
    let n = conn.execute("DELETE FROM queues WHERE queue_id = ?1", params![queue_id])?;
    Ok(n > 0)
}

pub(crate) fn update_queue_max_concurrent_in_conn(
    conn: &Connection,
    queue_id: &str,
    max_concurrent: usize,
) -> Result<bool> {
    let mut stmt = conn.prepare_cached(
        "UPDATE queues SET max_concurrent = ?2, updated_at = ?3 WHERE queue_id = ?1",
    )?;
    let n = stmt.execute(params![queue_id, max_concurrent.max(1) as i64, unix_now()])?;
    Ok(n > 0)
}

pub(crate) fn set_queue_running_in_conn(
    conn: &Connection,
    queue_id: &str,
    running: bool,
) -> Result<bool> {
    let mut stmt = conn.prepare_cached(
        "UPDATE queues SET running = ?2, updated_at = ?3 WHERE queue_id = ?1",
    )?;
    let n = stmt.execute(params![queue_id, if running { 1i64 } else { 0i64 }, unix_now()])?;
    Ok(n > 0)
}

pub(crate) fn next_queue_order_in_conn(conn: &Connection, queue_id: &str) -> Result<i64> {
    let mut stmt = conn.prepare_cached(
        "SELECT COALESCE(MAX(queue_order), 0) FROM tasks WHERE queue_id = ?1",
    )?;
    let max_order: i64 = stmt.query_row(params![queue_id], |row| row.get(0))?;
    Ok(max_order.saturating_add(1))
}

pub(crate) fn update_task_queue_order_in_conn(
    conn: &Connection,
    task_id: &str,
    queue_order: i64,
) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "UPDATE tasks SET queue_order = ?2, updated_at = ?3 WHERE task_id = ?1",
    )?;
    stmt.execute(params![task_id, queue_order, unix_now()])?;
    Ok(())
}

pub(crate) fn update_task_queue_orders_batch_in_conn(
    conn: &mut Connection,
    updates: &[(String, i64)],
) -> Result<()> {
    if updates.is_empty() {
        return Ok(());
    }
    let now = unix_now();
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE tasks SET queue_order = ?2, updated_at = ?3 WHERE task_id = ?1",
        )?;
        for (task_id, queue_order) in updates {
            stmt.execute(params![task_id, queue_order, now])?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn queue_type_to_str(qt: QueueType) -> &'static str {
    match qt {
        QueueType::Download => "download",
        QueueType::Sync => "sync",
    }
}

fn parse_queue_type(raw: &str) -> QueueType {
    match raw.trim().to_ascii_lowercase().as_str() {
        "sync" => QueueType::Sync,
        _ => QueueType::Download,
    }
}

fn completion_action_to_str(action: QueueCompletionAction) -> &'static str {
    match action {
        QueueCompletionAction::None => "none",
        QueueCompletionAction::ExitApp => "exit_app",
        QueueCompletionAction::Sleep => "sleep",
        QueueCompletionAction::Shutdown => "shutdown",
    }
}

fn parse_completion_action(raw: &str) -> QueueCompletionAction {
    match raw.trim().to_ascii_lowercase().as_str() {
        "exit_app" => QueueCompletionAction::ExitApp,
        "sleep" => QueueCompletionAction::Sleep,
        "shutdown" => QueueCompletionAction::Shutdown,
        _ => QueueCompletionAction::None,
    }
}

fn row_to_queue(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredQueue> {
    let queue_type_raw: Option<String> = row.get(2)?;
    let queue_type = queue_type_raw
        .as_deref()
        .map(parse_queue_type)
        .unwrap_or_default();
    let start_on_startup = row.get::<_, i64>(6)? != 0;
    let one_time_date: Option<String> = row.get(7)?;
    let wake_from_sleep = row.get::<_, i64>(14)? != 0;
    let sched_raw: Option<String> = row.get(10)?;
    let mut schedule = sched_raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<QueueScheduleDto>(s).ok())
        .unwrap_or_default();
    schedule.start_on_startup = start_on_startup || schedule.start_on_startup;
    if one_time_date.is_some() {
        schedule.one_time_date = one_time_date;
    }
    schedule.wake_from_sleep = wake_from_sleep || schedule.wake_from_sleep;

    let action_raw: Option<String> = row.get(11)?;
    let completion_action = action_raw
        .as_deref()
        .map(parse_completion_action)
        .unwrap_or_default();
    Ok(StoredQueue {
        queue_id: row.get(0)?,
        name: row.get(1)?,
        queue_type,
        max_concurrent: row.get::<_, i64>(3)?.max(1) as usize,
        running: row.get::<_, i64>(4)? != 0,
        sync_interval_mins: row.get::<_, i64>(5)?.max(1) as u32,
        retry_interval_secs: row.get::<_, i64>(8)?.max(0) as u64,
        max_retries: row.get::<_, i64>(9)?.max(0) as u32,
        schedule,
        completion_action,
        completion_command: row.get(12)?,
        force_shutdown: row.get::<_, i64>(13)? != 0,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
    })
}
