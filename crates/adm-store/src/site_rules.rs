use adm_ipc::SiteRule;
use rusqlite::{params, Connection};

use crate::{unix_now, Result};

pub fn default_site_rules() -> Vec<SiteRule> {
    vec![SiteRule {
        id: "generic_json_player".into(),
        name: "Generic JSON Media API".into(),
        host_patterns: vec!["*".into()],
        title_selector: Some("h1, meta[property='og:title']".into()),
        response_url_patterns: vec![
            "playinfo".into(),
            "manifest".into(),
            "playlist".into(),
            "playback".into(),
        ],
        media_json_paths: vec![
            "data.play_url".into(),
            "data.hls_url".into(),
            "data.dash_url".into(),
            "sources.*.src".into(),
            "streams.*.url".into(),
        ],
        media_regexes: vec![r#"https?://[^\s"'<>]+\.(?:m3u8|mpd)(?:\?[^\s"'<>]*)?"#.into()],
        enabled: true,
    }]
}

pub(crate) fn init_site_rules_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS site_rules (
            id TEXT PRIMARY KEY,
            version INTEGER NOT NULL DEFAULT 1,
            rules_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );",
    )?;
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM site_rules", [], |r| r.get(0))?;
    if count == 0 {
        let json = serde_json::to_string(&default_site_rules())?;
        conn.execute(
            "INSERT INTO site_rules (id, version, rules_json, updated_at) VALUES ('active', 1, ?1, ?2)",
            params![json, unix_now()],
        )?;
    }
    Ok(())
}

pub(crate) fn load_site_rules_from_conn(conn: &Connection) -> Result<(u64, Vec<SiteRule>)> {
    let mut stmt = conn.prepare("SELECT version, rules_json FROM site_rules WHERE id = 'active'")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let version = row.get::<_, i64>(0)?.max(1) as u64;
        let json: String = row.get(1)?;
        let rules: Vec<SiteRule> = serde_json::from_str(&json).unwrap_or_else(|_| default_site_rules());
        Ok((version, rules))
    } else {
        Ok((1, default_site_rules()))
    }
}

pub(crate) fn save_site_rules_to_conn(conn: &Connection, rules: &[SiteRule]) -> Result<u64> {
    let (cur_ver, _) = load_site_rules_from_conn(conn)?;
    let next_ver = cur_ver.saturating_add(1);
    let json = serde_json::to_string(rules)?;
    conn.execute(
        "INSERT INTO site_rules (id, version, rules_json, updated_at)
         VALUES ('active', ?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET
            version = excluded.version,
            rules_json = excluded.rules_json,
            updated_at = excluded.updated_at",
        params![next_ver as i64, json, unix_now()],
    )?;
    Ok(next_ver)
}
