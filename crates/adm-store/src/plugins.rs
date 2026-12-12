use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Result, TaskStore};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredPluginState {
    pub plugin_id: String,
    pub enabled: bool,
    pub approved_permissions_hash: Option<String>,
    pub approved_permissions_json: String,
    pub settings_json: String,
    pub last_diagnostic: Option<String>,
    pub updated_at: i64,
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn init_plugins_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS plugin_states (
            plugin_id TEXT PRIMARY KEY,
            enabled INTEGER NOT NULL DEFAULT 1,
            approved_permissions_hash TEXT,
            approved_permissions_json TEXT NOT NULL DEFAULT '{}',
            settings_json TEXT NOT NULL DEFAULT '{}',
            last_diagnostic TEXT,
            updated_at INTEGER NOT NULL DEFAULT 0
        );",
    )?;
    Ok(())
}

pub(crate) fn list_plugin_states_from_conn(conn: &Connection) -> Result<Vec<StoredPluginState>> {
    let mut stmt = conn.prepare(
        "SELECT plugin_id, enabled, approved_permissions_hash, approved_permissions_json,
                settings_json, last_diagnostic, updated_at
         FROM plugin_states
         ORDER BY plugin_id ASC",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(StoredPluginState {
                plugin_id: row.get(0)?,
                enabled: row.get::<_, i64>(1)? != 0,
                approved_permissions_hash: row.get(2)?,
                approved_permissions_json: row.get(3)?,
                settings_json: row.get(4)?,
                last_diagnostic: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub(crate) fn get_plugin_state_from_conn(
    conn: &Connection,
    plugin_id: &str,
) -> Result<Option<StoredPluginState>> {
    let row = conn
        .query_row(
            "SELECT plugin_id, enabled, approved_permissions_hash, approved_permissions_json,
                    settings_json, last_diagnostic, updated_at
             FROM plugin_states
             WHERE plugin_id = ?1",
            params![plugin_id],
            |row| {
                Ok(StoredPluginState {
                    plugin_id: row.get(0)?,
                    enabled: row.get::<_, i64>(1)? != 0,
                    approved_permissions_hash: row.get(2)?,
                    approved_permissions_json: row.get(3)?,
                    settings_json: row.get(4)?,
                    last_diagnostic: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

pub(crate) fn upsert_plugin_state_in_conn(
    conn: &Connection,
    state: &StoredPluginState,
) -> Result<()> {
    let updated_at = if state.updated_at > 0 {
        state.updated_at
    } else {
        now_unix_secs()
    };
    conn.execute(
        "INSERT INTO plugin_states (
            plugin_id, enabled, approved_permissions_hash, approved_permissions_json,
            settings_json, last_diagnostic, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(plugin_id) DO UPDATE SET
            enabled = excluded.enabled,
            approved_permissions_hash = excluded.approved_permissions_hash,
            approved_permissions_json = excluded.approved_permissions_json,
            settings_json = excluded.settings_json,
            last_diagnostic = excluded.last_diagnostic,
            updated_at = excluded.updated_at",
        params![
            state.plugin_id,
            if state.enabled { 1i64 } else { 0i64 },
            state.approved_permissions_hash,
            state.approved_permissions_json,
            state.settings_json,
            state.last_diagnostic,
            updated_at,
        ],
    )?;
    Ok(())
}

pub(crate) fn update_plugin_diagnostic_in_conn(
    conn: &Connection,
    plugin_id: &str,
    diagnostic: Option<&str>,
) -> Result<()> {
    let now = now_unix_secs();
    let changed = conn.execute(
        "UPDATE plugin_states SET last_diagnostic = ?2, updated_at = ?3 WHERE plugin_id = ?1",
        params![plugin_id, diagnostic, now],
    )?;
    if changed == 0 {
        conn.execute(
            "INSERT INTO plugin_states (
                plugin_id, enabled, approved_permissions_hash, approved_permissions_json,
                settings_json, last_diagnostic, updated_at
             ) VALUES (?1, 1, NULL, '{}', '{}', ?2, ?3)",
            params![plugin_id, diagnostic, now],
        )?;
    }
    Ok(())
}

pub(crate) fn delete_plugin_state_in_conn(conn: &Connection, plugin_id: &str) -> Result<bool> {
    let changed = conn.execute(
        "DELETE FROM plugin_states WHERE plugin_id = ?1",
        params![plugin_id],
    )?;
    Ok(changed > 0)
}

impl TaskStore {
    pub fn list_plugin_states(&self) -> Result<Vec<StoredPluginState>> {
        let conn = self.conn.lock().unwrap();
        list_plugin_states_from_conn(&conn)
    }

    pub fn get_plugin_state(&self, plugin_id: &str) -> Result<Option<StoredPluginState>> {
        let conn = self.conn.lock().unwrap();
        get_plugin_state_from_conn(&conn, plugin_id)
    }

    pub fn upsert_plugin_state(&self, state: &StoredPluginState) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        upsert_plugin_state_in_conn(&conn, state)
    }

    pub fn set_plugin_diagnostic(
        &self,
        plugin_id: &str,
        diagnostic: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        update_plugin_diagnostic_in_conn(&conn, plugin_id, diagnostic)
    }

    pub fn delete_plugin_state(&self, plugin_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        delete_plugin_state_in_conn(&conn, plugin_id)
    }
}

#[cfg(test)]
#[path = "plugins_tests.rs"]
mod plugins_tests;
