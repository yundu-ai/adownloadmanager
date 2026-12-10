use adm_ipc::CategoryRule;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

use crate::Result;

pub fn default_categories() -> Vec<CategoryRule> {
    vec![
        CategoryRule {
            id: "video".into(),
            name: "Video".into(),
            extensions: vec![
                "mp4", "mkv", "webm", "avi", "mov", "flv", "ts", "m4v", "mpeg", "mpg", "wmv",
                "rmvb", "3gp",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            domain_patterns: vec![],
            save_dir: "Video".into(),
            sort_order: 10,
        },
        CategoryRule {
            id: "music".into(),
            name: "Music".into(),
            extensions: vec!["mp3", "flac", "wav", "aac", "m4a", "ogg", "opus", "wma"]
                .into_iter()
                .map(String::from)
                .collect(),
            domain_patterns: vec![],
            save_dir: "Music".into(),
            sort_order: 20,
        },
        CategoryRule {
            id: "compressed".into(),
            name: "Compressed".into(),
            extensions: vec!["zip", "rar", "7z", "tar", "gz", "gzip", "xz", "bz2", "zst"]
                .into_iter()
                .map(String::from)
                .collect(),
            domain_patterns: vec![],
            save_dir: "Compressed".into(),
            sort_order: 30,
        },
        CategoryRule {
            id: "programs".into(),
            name: "Programs".into(),
            extensions: vec!["exe", "msi", "dmg", "apk", "deb", "rpm", "appimage"]
                .into_iter()
                .map(String::from)
                .collect(),
            domain_patterns: vec![],
            save_dir: "Programs".into(),
            sort_order: 40,
        },
        CategoryRule {
            id: "documents".into(),
            name: "Documents".into(),
            extensions: vec![
                "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "epub", "md", "csv",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            domain_patterns: vec![],
            save_dir: "Documents".into(),
            sort_order: 50,
        },
        CategoryRule {
            id: "general".into(),
            name: "General".into(),
            extensions: vec![],
            domain_patterns: vec![],
            save_dir: "General".into(),
            sort_order: 100,
        },
    ]
}

pub(crate) fn init_categories_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS categories (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            extensions_json TEXT NOT NULL DEFAULT '[]',
            domain_patterns_json TEXT NOT NULL DEFAULT '[]',
            save_dir TEXT NOT NULL DEFAULT '',
            sort_order INTEGER NOT NULL DEFAULT 0
        );",
    )?;
    seed_default_categories(conn)?;
    Ok(())
}

pub(crate) fn seed_default_categories(conn: &Connection) -> Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM categories", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    for cat in default_categories() {
        upsert_category_to_conn(conn, &cat)?;
    }
    Ok(())
}

pub fn normalize_extensions(exts: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in exts {
        let cleaned = raw.trim().trim_start_matches('.').to_ascii_lowercase();
        if !cleaned.is_empty() && !out.contains(&cleaned) {
            out.push(cleaned);
        }
    }
    out
}

pub fn normalize_domain_patterns(patterns: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in patterns {
        let cleaned = raw.trim().to_ascii_lowercase();
        if !cleaned.is_empty() && !out.contains(&cleaned) {
            out.push(cleaned);
        }
    }
    out
}

pub(crate) fn list_categories_from_conn(conn: &Connection) -> Result<Vec<CategoryRule>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, extensions_json, domain_patterns_json, save_dir, sort_order
         FROM categories
         ORDER BY sort_order ASC, name ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        let exts_json: String = row.get(2)?;
        let extensions: Vec<String> = serde_json::from_str(&exts_json).unwrap_or_default();
        let dom_json: String = row.get(3)?;
        let domain_patterns: Vec<String> = serde_json::from_str(&dom_json).unwrap_or_default();
        Ok(CategoryRule {
            id: row.get(0)?,
            name: row.get(1)?,
            extensions,
            domain_patterns,
            save_dir: row.get(4)?,
            sort_order: row.get(5)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub(crate) fn upsert_category_to_conn(conn: &Connection, cat: &CategoryRule) -> Result<()> {
    let norm_exts = normalize_extensions(&cat.extensions);
    let exts_json = serde_json::to_string(&norm_exts)?;
    let norm_doms = normalize_domain_patterns(&cat.domain_patterns);
    let doms_json = serde_json::to_string(&norm_doms)?;
    conn.execute(
        "INSERT INTO categories (id, name, extensions_json, domain_patterns_json, save_dir, sort_order)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            extensions_json = excluded.extensions_json,
            domain_patterns_json = excluded.domain_patterns_json,
            save_dir = excluded.save_dir,
            sort_order = excluded.sort_order",
        params![
            cat.id.trim(),
            cat.name.trim(),
            exts_json,
            doms_json,
            cat.save_dir.trim(),
            cat.sort_order,
        ],
    )?;
    Ok(())
}

pub(crate) fn delete_category_from_conn(conn: &Connection, id: &str) -> Result<bool> {
    let n = conn.execute("DELETE FROM categories WHERE id = ?1", params![id])?;
    Ok(n > 0)
}

/// Extract lowercase file extension (without leading dot), returning `None` for extensionless or dotfiles.
fn file_extension_lower(filename: &str) -> Option<String> {
    let base = Path::new(filename).file_name()?.to_str()?;
    let (stem, ext) = base.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

/// Match a filename and task kind (`"file"` | `"media"`) against persisted `CategoryRule`s.
pub fn match_category<'a>(
    categories: &'a [CategoryRule],
    filename: &str,
    task_kind: &str,
) -> Option<&'a CategoryRule> {
    if task_kind == "media" {
        if let Some(video) = categories
            .iter()
            .find(|c| c.id.eq_ignore_ascii_case("video") || c.name.eq_ignore_ascii_case("video"))
        {
            return Some(video);
        }
    }

    if let Some(ext) = file_extension_lower(filename) {
        if let Some(found) = categories
            .iter()
            .find(|c| c.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext)))
        {
            return Some(found);
        }
    }

    categories
        .iter()
        .find(|c| c.id.eq_ignore_ascii_case("general") || c.name.eq_ignore_ascii_case("general"))
}

/// Resolve the target directory for a matched category rule relative to `base_download_dir`.
pub fn resolve_category_dir(
    base_download_dir: &Path,
    rule: Option<&CategoryRule>,
    fallback_name: &str,
) -> PathBuf {
    if let Some(cat) = rule {
        let dir = cat.save_dir.trim();
        if !dir.is_empty() {
            let p = PathBuf::from(dir);
            return if p.is_absolute() {
                p
            } else {
                base_download_dir.join(p)
            };
        }
        if !cat.name.trim().is_empty() {
            return base_download_dir.join(cat.name.trim());
        }
    }
    base_download_dir.join(fallback_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TaskStore;

    #[test]
    fn seeds_defaults_and_supports_crud_and_matching() {
        let store = TaskStore::open_in_memory().unwrap();
        let cats = store.list_categories().unwrap();
        assert_eq!(cats.len(), 6);
        assert_eq!(cats[0].id, "video");
        assert_eq!(cats.last().unwrap().id, "general");

        let matched = match_category(&cats, "movie.MKV", "file").unwrap();
        assert_eq!(matched.name, "Video");

        let media = match_category(&cats, "stream.bin", "media").unwrap();
        assert_eq!(media.name, "Video");

        let fallback = match_category(&cats, "unknown.xyz", "file").unwrap();
        assert_eq!(fallback.name, "General");

        store
            .upsert_category(&CategoryRule {
                id: "iso".into(),
                name: "ISO".into(),
                extensions: vec![".ISO".into(), "img".into(), "iso".into()],
                domain_patterns: vec!["*.Ubuntu.com".into(), "*.ubuntu.com".into()],
                save_dir: "Images".into(),
                sort_order: 5,
            })
            .unwrap();
        let cats2 = store.list_categories().unwrap();
        assert_eq!(cats2[0].id, "iso");
        assert_eq!(cats2[0].extensions, vec!["iso", "img"]);
        assert_eq!(cats2[0].domain_patterns, vec!["*.ubuntu.com"]);

        let iso_match = match_category(&cats2, "ubuntu.iso", "file").unwrap();
        assert_eq!(
            resolve_category_dir(Path::new("/dl"), Some(iso_match), "General"),
            PathBuf::from("/dl").join("Images")
        );

        assert!(store.delete_category("iso").unwrap());
        assert!(!store.delete_category("iso").unwrap());
    }
}
