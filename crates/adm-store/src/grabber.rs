use adm_ipc::{
    GrabberProjectConfigDto, GrabberProjectStatusDto, GrabberResourceDto, GrabberTemplateDto,
};
use rusqlite::{params, Connection};

use crate::{unix_now, Result};

pub(crate) fn init_grabber_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS grabber_projects (
            project_id TEXT PRIMARY KEY,
            config_json TEXT NOT NULL,
            state TEXT NOT NULL DEFAULT 'idle',
            pages_crawled INTEGER NOT NULL DEFAULT 0,
            resources_json TEXT NOT NULL DEFAULT '[]',
            updated_at INTEGER NOT NULL
        );",
    )?;
    Ok(())
}

pub(crate) fn init_grabber_templates_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS grabber_templates (
            template_id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            is_builtin INTEGER NOT NULL DEFAULT 0,
            config_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );",
    )?;
    Ok(())
}

pub(crate) fn list_grabber_projects_from_conn(
    conn: &Connection,
) -> Result<Vec<GrabberProjectStatusDto>> {
    let mut stmt = conn.prepare(
        "SELECT config_json, state, pages_crawled, resources_json
         FROM grabber_projects
         ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        let cfg_raw: String = row.get(0)?;
        let state: String = row.get(1)?;
        let pages: i64 = row.get(2)?;
        let res_raw: String = row.get(3)?;
        Ok((cfg_raw, state, pages, res_raw))
    })?;
    let mut out = Vec::new();
    for r in rows {
        let (cfg_raw, state, pages, res_raw) = r?;
        if let Ok(config) = serde_json::from_str::<GrabberProjectConfigDto>(&cfg_raw) {
            let resources: Vec<GrabberResourceDto> =
                serde_json::from_str(&res_raw).unwrap_or_default();
            out.push(GrabberProjectStatusDto {
                config,
                state,
                pages_crawled: pages.max(0) as usize,
                resources,
            });
        }
    }
    Ok(out)
}

pub(crate) fn upsert_grabber_project_in_conn(
    conn: &Connection,
    project: &GrabberProjectStatusDto,
) -> Result<()> {
    let cfg_json = serde_json::to_string(&project.config)?;
    let res_json = serde_json::to_string(&project.resources)?;
    conn.execute(
        "INSERT INTO grabber_projects (project_id, config_json, state, pages_crawled, resources_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(project_id) DO UPDATE SET
            config_json = excluded.config_json,
            state = excluded.state,
            pages_crawled = excluded.pages_crawled,
            resources_json = excluded.resources_json,
            updated_at = excluded.updated_at",
        params![
            project.config.project_id,
            cfg_json,
            project.state,
            project.pages_crawled as i64,
            res_json,
            unix_now(),
        ],
    )?;
    Ok(())
}

pub(crate) fn delete_grabber_project_from_conn(
    conn: &Connection,
    project_id: &str,
) -> Result<bool> {
    let n = conn.execute(
        "DELETE FROM grabber_projects WHERE project_id = ?1",
        params![project_id],
    )?;
    Ok(n > 0)
}

pub(crate) fn list_grabber_templates_from_conn(
    conn: &Connection,
) -> Result<Vec<GrabberTemplateDto>> {
    let mut stmt = conn.prepare(
        "SELECT template_id, name, is_builtin, config_json, updated_at
         FROM grabber_templates
         ORDER BY is_builtin DESC, name ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(GrabberTemplateDto {
            template_id: row.get(0)?,
            name: row.get(1)?,
            is_builtin: row.get::<_, i64>(2)? != 0,
            config_json: row.get(3)?,
            updated_at: row.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub(crate) fn upsert_grabber_template_in_conn(
    conn: &Connection,
    tpl: &GrabberTemplateDto,
) -> Result<()> {
    let updated = if tpl.updated_at > 0 {
        tpl.updated_at
    } else {
        unix_now()
    };
    conn.execute(
        "INSERT INTO grabber_templates (template_id, name, is_builtin, config_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(template_id) DO UPDATE SET
            name = excluded.name,
            is_builtin = excluded.is_builtin,
            config_json = excluded.config_json,
            updated_at = excluded.updated_at",
        params![
            tpl.template_id,
            tpl.name,
            if tpl.is_builtin { 1i64 } else { 0i64 },
            tpl.config_json,
            updated,
        ],
    )?;
    Ok(())
}

pub(crate) fn delete_grabber_template_from_conn(
    conn: &Connection,
    template_id: &str,
) -> Result<bool> {
    let n = conn.execute(
        "DELETE FROM grabber_templates WHERE template_id = ?1",
        params![template_id],
    )?;
    Ok(n > 0)
}
