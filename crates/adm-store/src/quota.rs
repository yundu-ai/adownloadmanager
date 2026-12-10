use rusqlite::{params, Connection};

use crate::Result;

pub(crate) fn init_quota_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS download_quota_ledger (
            bucket_minute INTEGER PRIMARY KEY,
            bytes INTEGER NOT NULL DEFAULT 0
        );",
    )?;
    Ok(())
}

pub(crate) fn record_quota_bytes_in_conn(
    conn: &Connection,
    bucket_minute: i64,
    bytes: u64,
) -> Result<()> {
    if bytes == 0 {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO download_quota_ledger (bucket_minute, bytes)
         VALUES (?1, ?2)
         ON CONFLICT(bucket_minute) DO UPDATE SET
            bytes = bytes + excluded.bytes",
        params![bucket_minute, bytes as i64],
    )?;
    Ok(())
}

pub(crate) fn sum_quota_bytes_since_in_conn(
    conn: &Connection,
    min_bucket_minute: i64,
) -> Result<u64> {
    let total: i64 = conn.query_row(
        "SELECT COALESCE(SUM(bytes), 0)
         FROM download_quota_ledger
         WHERE bucket_minute >= ?1",
        params![min_bucket_minute],
        |row| row.get(0),
    )?;
    Ok(total.max(0) as u64)
}

pub(crate) fn prune_quota_before_in_conn(
    conn: &Connection,
    min_bucket_minute: i64,
) -> Result<usize> {
    let n = conn.execute(
        "DELETE FROM download_quota_ledger WHERE bucket_minute < ?1",
        params![min_bucket_minute],
    )?;
    Ok(n)
}
