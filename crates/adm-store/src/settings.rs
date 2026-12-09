use rusqlite::{params, Connection};

pub use adm_ipc::{
    default_capture_extensions, default_download_dir, default_excluded_domains, default_user_agent,
    AppSettings, HostConnectionRule, SiteLogin,
};

use crate::Result;

pub(crate) fn init_settings_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS app_settings (
            key TEXT PRIMARY KEY,
            value_json TEXT NOT NULL
        );",
    )?;
    Ok(())
}

pub(crate) fn load_saved_settings_from_conn(conn: &Connection) -> Result<Option<AppSettings>> {
    let mut stmt = conn.prepare("SELECT value_json FROM app_settings WHERE key = 'main'")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let json: String = row.get(0)?;
        if let Ok(parsed) = serde_json::from_str::<AppSettings>(&json) {
            return Ok(Some(parsed));
        }
    }
    Ok(None)
}

pub(crate) fn load_settings_from_conn(conn: &Connection) -> Result<AppSettings> {
    Ok(load_saved_settings_from_conn(conn)?.unwrap_or_default())
}

pub(crate) fn save_settings_to_conn(conn: &Connection, settings: &AppSettings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings)?;
    conn.execute(
        "INSERT INTO app_settings (key, value_json) VALUES ('main', ?1)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
        params![json],
    )?;
    Ok(())
}
