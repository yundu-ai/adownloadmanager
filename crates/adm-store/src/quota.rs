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

pub(crate) fn sum_quota_bytes_in_range_in_conn(
    conn: &Connection,
    min_bucket: i64,
    max_bucket: i64,
) -> Result<u64> {
    let total: i64 = conn.query_row(
        "SELECT COALESCE(SUM(bytes), 0)
         FROM download_quota_ledger
         WHERE bucket_minute >= ?1 AND bucket_minute <= ?2",
        params![min_bucket, max_bucket],
        |row| row.get(0),
    )?;
    Ok(total.max(0) as u64)
}

pub(crate) fn list_quota_buckets_in_range_in_conn(
    conn: &Connection,
    min_bucket: i64,
    max_bucket: i64,
) -> Result<Vec<(i64, u64)>> {
    let mut stmt = conn.prepare(
        "SELECT bucket_minute, bytes
         FROM download_quota_ledger
         WHERE bucket_minute >= ?1 AND bucket_minute <= ?2 AND bytes > 0
         ORDER BY bucket_minute ASC",
    )?;
    let rows = stmt.query_map(params![min_bucket, max_bucket], |row| {
        let b: i64 = row.get(0)?;
        let bytes: i64 = row.get(1)?;
        Ok((b, bytes.max(0) as u64))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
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

pub(crate) fn prune_quota_in_range_in_conn(
    conn: &Connection,
    low_inclusive: i64,
    high_exclusive: i64,
) -> Result<usize> {
    let n = conn.execute(
        "DELETE FROM download_quota_ledger WHERE bucket_minute >= ?1 AND bucket_minute < ?2",
        params![low_inclusive, high_exclusive],
    )?;
    Ok(n)
}
