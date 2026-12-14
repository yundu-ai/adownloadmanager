use adm_ipc::{
    GrabberLayoutMode, GrabberProjectConfigDto, GrabberProjectStatusDto, GrabberResourceDto,
    GrabberTemplateDto, QueueScheduleDto,
};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::{unix_now, Result};

/// Built-in preset Grabber Project templates seeded into `grabber_templates`.
pub fn default_grabber_templates() -> Vec<GrabberTemplateDto> {
    let mk_preset = |id: &str, name: &str, cfg: GrabberProjectConfigDto| GrabberTemplateDto {
        template_id: id.into(),
        name: name.into(),
        is_builtin: true,
        config_json: serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into()),
        updated_at: 0,
    };

    vec![
        mk_preset(
            "preset-all-images",
            "全站图片 / All Images",
            GrabberProjectConfigDto {
                name: "全站图片 / All Images".into(),
                include_extensions: vec![
                    "jpg", "jpeg", "png", "gif", "webp", "svg", "avif", "bmp", "ico",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                ..Default::default()
            },
        ),
        mk_preset(
            "preset-all-media",
            "全站音视频 / All Audio & Video",
            GrabberProjectConfigDto {
                name: "全站音视频 / All Audio & Video".into(),
                include_extensions: vec![
                    "mp4", "mkv", "webm", "mov", "flv", "mp3", "aac", "m4a", "flac", "ogg", "wav",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                ..Default::default()
            },
        ),
        mk_preset(
            "preset-all-docs",
            "全站文档 / All Documents",
            GrabberProjectConfigDto {
                name: "全站文档 / All Documents".into(),
                include_extensions: vec![
                    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv",
                    "epub", "zip", "7z", "rar",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                ..Default::default()
            },
        ),
        mk_preset(
            "preset-offline-mirror",
            "离线整站镜像 / Offline Site Mirror",
            GrabberProjectConfigDto {
                name: "离线整站镜像 / Offline Site Mirror".into(),
                layout_mode: GrabberLayoutMode::MirrorDirectory,
                rewrite_links_for_offline: true,
                include_extensions: vec![
                    "html", "htm", "css", "js", "jpg", "jpeg", "png", "gif", "webp", "svg",
                    "woff", "woff2", "ttf", "ico",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                ..Default::default()
            },
        ),
    ]
}

#[derive(Serialize)]
struct GrabberConfigExt<'a> {
    external_max_depth: u8,
    forbid_parent_directory: bool,
    include_domain_patterns: &'a [String],
    exclude_domain_patterns: &'a [String],
    include_path_patterns: &'a [String],
    exclude_path_patterns: &'a [String],
    exclude_extensions: &'a [String],
    filename_patterns: &'a [String],
    hide_duplicate_files: bool,
    auto_download: bool,
    rewrite_links_for_offline: bool,
    schedule: &'a Option<QueueScheduleDto>,
}

fn serialize_config_ext(cfg: &GrabberProjectConfigDto) -> Result<String> {
    let ext = GrabberConfigExt {
        external_max_depth: cfg.external_max_depth,
        forbid_parent_directory: cfg.forbid_parent_directory,
        include_domain_patterns: &cfg.include_domain_patterns,
        exclude_domain_patterns: &cfg.exclude_domain_patterns,
        include_path_patterns: &cfg.include_path_patterns,
        exclude_path_patterns: &cfg.exclude_path_patterns,
        exclude_extensions: &cfg.exclude_extensions,
        filename_patterns: &cfg.filename_patterns,
        hide_duplicate_files: cfg.hide_duplicate_files,
        auto_download: cfg.auto_download,
        rewrite_links_for_offline: cfg.rewrite_links_for_offline,
        schedule: &cfg.schedule,
    };
    Ok(serde_json::to_string(&ext)?)
}

fn deserialize_merged_config(cfg_raw: &str, ext_raw: &str) -> Option<GrabberProjectConfigDto> {
    let mut base_val = serde_json::from_str::<serde_json::Value>(cfg_raw).ok()?;
    if let (Some(base_obj), Ok(serde_json::Value::Object(ext_obj))) = (
        base_val.as_object_mut(),
        serde_json::from_str::<serde_json::Value>(ext_raw),
    ) {
        for (k, v) in ext_obj {
            base_obj.insert(k, v);
        }
    }
    serde_json::from_value::<GrabberProjectConfigDto>(base_val).ok()
}

pub(crate) fn init_grabber_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS grabber_projects (
            project_id TEXT PRIMARY KEY,
            config_json TEXT NOT NULL,
            config_ext_json TEXT NOT NULL DEFAULT '{}',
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
    seed_builtin_grabber_templates(conn)?;
    Ok(())
}

pub(crate) fn seed_builtin_grabber_templates(conn: &Connection) -> Result<()> {
    let now = unix_now();
    for tpl in default_grabber_templates() {
        conn.execute(
            "INSERT OR IGNORE INTO grabber_templates (template_id, name, is_builtin, config_json, updated_at)
             VALUES (?1, ?2, 1, ?3, ?4)",
            params![tpl.template_id, tpl.name, tpl.config_json, now],
        )?;
    }
    Ok(())
}

pub(crate) fn list_grabber_projects_from_conn(
    conn: &Connection,
) -> Result<Vec<GrabberProjectStatusDto>> {
    let mut stmt = conn.prepare(
        "SELECT config_json, config_ext_json, state, pages_crawled, resources_json
         FROM grabber_projects
         ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        let cfg_raw: String = row.get(0)?;
        let ext_raw: String = row.get(1)?;
        let state: String = row.get(2)?;
        let pages: i64 = row.get(3)?;
        let res_raw: String = row.get(4)?;
        Ok((cfg_raw, ext_raw, state, pages, res_raw))
    })?;
    let mut out = Vec::new();
    for r in rows {
        let (cfg_raw, ext_raw, state, pages, res_raw) = r?;
        if let Some(config) = deserialize_merged_config(&cfg_raw, &ext_raw) {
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
    let ext_json = serialize_config_ext(&project.config)?;
    let res_json = serde_json::to_string(&project.resources)?;
    conn.execute(
        "INSERT INTO grabber_projects (project_id, config_json, config_ext_json, state, pages_crawled, resources_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(project_id) DO UPDATE SET
            config_json = excluded.config_json,
            config_ext_json = excluded.config_ext_json,
            state = excluded.state,
            pages_crawled = excluded.pages_crawled,
            resources_json = excluded.resources_json,
            updated_at = excluded.updated_at",
        params![
            project.config.project_id,
            cfg_json,
            ext_json,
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
         ORDER BY is_builtin DESC, template_id ASC",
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
        "DELETE FROM grabber_templates WHERE template_id = ?1 AND is_builtin = 0",
        params![template_id],
    )?;
    Ok(n > 0)
}

#[cfg(test)]
#[path = "grabber_tests.rs"]
mod tests;
