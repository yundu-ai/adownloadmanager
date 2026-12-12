use adm_ipc::{AuthStatus, PublishAccountDto, PublishPlatform};
use rusqlite::{params, Connection};

use crate::{unix_now, Result};

pub(crate) fn init_publish_accounts_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS publish_accounts (
            id TEXT PRIMARY KEY,
            platform TEXT NOT NULL,
            alias TEXT NOT NULL,
            is_default INTEGER NOT NULL DEFAULT 0,
            credential_dir_key TEXT NOT NULL,
            biliup_auth_status TEXT NOT NULL DEFAULT 'unauthenticated',
            bili_cli_auth_status TEXT NOT NULL DEFAULT 'unauthenticated',
            douyin_cli_auth_status TEXT NOT NULL DEFAULT 'unauthenticated',
            remote_uid TEXT,
            remote_nickname TEXT,
            remote_avatar_url TEXT,
            expires_at INTEGER,
            last_checked_at INTEGER,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_publish_accounts_platform ON publish_accounts(platform, is_default DESC, created_at ASC);",
    )?;
    Ok(())
}

const SELECT_ACCOUNT_COLS: &str =
    "id, platform, alias, is_default, credential_dir_key,
     biliup_auth_status, bili_cli_auth_status, douyin_cli_auth_status,
     remote_uid, remote_nickname, remote_avatar_url,
     expires_at, last_checked_at, created_at, updated_at";

fn row_to_account(row: &rusqlite::Row<'_>) -> rusqlite::Result<PublishAccountDto> {
    let platform_raw: String = row.get(1)?;
    let platform = PublishPlatform::parse(&platform_raw).unwrap_or(PublishPlatform::Bilibili);
    let biliup_st: String = row.get(5)?;
    let bili_cli_st: String = row.get(6)?;
    let douyin_st: String = row.get(7)?;
    Ok(PublishAccountDto {
        id: row.get(0)?,
        platform,
        alias: row.get(2)?,
        is_default: row.get::<_, i64>(3)? != 0,
        credential_dir_key: row.get(4)?,
        biliup_auth_status: AuthStatus::parse(&biliup_st),
        bili_cli_auth_status: AuthStatus::parse(&bili_cli_st),
        douyin_cli_auth_status: AuthStatus::parse(&douyin_st),
        remote_uid: row.get(8)?,
        remote_nickname: row.get(9)?,
        remote_avatar_url: row.get(10)?,
        expires_at: row.get(11)?,
        last_checked_at: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
    })
}

pub(crate) fn list_publish_accounts_from_conn(conn: &Connection) -> Result<Vec<PublishAccountDto>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_ACCOUNT_COLS} FROM publish_accounts ORDER BY platform ASC, is_default DESC, created_at ASC"
    ))?;
    let rows = stmt.query_map([], row_to_account)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub(crate) fn get_publish_account_from_conn(
    conn: &Connection,
    account_id: &str,
) -> Result<Option<PublishAccountDto>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_ACCOUNT_COLS} FROM publish_accounts WHERE id = ?1"
    ))?;
    let mut rows = stmt.query_map(params![account_id], row_to_account)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub(crate) fn upsert_publish_account_in_conn(
    conn: &Connection,
    acc: &PublishAccountDto,
) -> Result<()> {
    if acc.is_default {
        conn.execute(
            "UPDATE publish_accounts SET is_default = 0, updated_at = ?2 WHERE platform = ?1 AND id != ?3",
            params![acc.platform.as_str(), unix_now(), acc.id],
        )?;
    }
    conn.execute(
        "INSERT INTO publish_accounts (
            id, platform, alias, is_default, credential_dir_key,
            biliup_auth_status, bili_cli_auth_status, douyin_cli_auth_status,
            remote_uid, remote_nickname, remote_avatar_url,
            expires_at, last_checked_at, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
        ON CONFLICT(id) DO UPDATE SET
            alias=excluded.alias,
            is_default=excluded.is_default,
            credential_dir_key=excluded.credential_dir_key,
            biliup_auth_status=excluded.biliup_auth_status,
            bili_cli_auth_status=excluded.bili_cli_auth_status,
            douyin_cli_auth_status=excluded.douyin_cli_auth_status,
            remote_uid=excluded.remote_uid,
            remote_nickname=excluded.remote_nickname,
            remote_avatar_url=excluded.remote_avatar_url,
            expires_at=excluded.expires_at,
            last_checked_at=excluded.last_checked_at,
            updated_at=excluded.updated_at",
        params![
            acc.id,
            acc.platform.as_str(),
            acc.alias,
            if acc.is_default { 1i64 } else { 0i64 },
            acc.credential_dir_key,
            acc.biliup_auth_status.as_str(),
            acc.bili_cli_auth_status.as_str(),
            acc.douyin_cli_auth_status.as_str(),
            acc.remote_uid,
            acc.remote_nickname,
            acc.remote_avatar_url,
            acc.expires_at,
            acc.last_checked_at,
            acc.created_at,
            acc.updated_at,
        ],
    )?;
    Ok(())
}

pub(crate) fn delete_publish_account_from_conn(
    conn: &Connection,
    account_id: &str,
) -> Result<bool> {
    let n = conn.execute("DELETE FROM publish_accounts WHERE id = ?1", params![account_id])?;
    Ok(n > 0)
}
