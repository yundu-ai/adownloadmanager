use adm_ipc::{CategoryRule, Envelope, MessageBody};
use adm_store::{default_categories, match_category, normalize_extensions, resolve_category_dir};
use std::path::PathBuf;
use tracing::warn;
use uuid::Uuid;

use super::DownloadManager;

impl DownloadManager {
    pub fn list_categories(&self) -> Vec<CategoryRule> {
        match self.store.list_categories() {
            Ok(list) if !list.is_empty() => list,
            Ok(_) => default_categories(),
            Err(e) => {
                warn!(error = %e, "failed to load categories from SQLite, falling back to defaults");
                default_categories()
            }
        }
    }

    pub fn upsert_category(&self, mut category: CategoryRule) -> Result<Vec<CategoryRule>, String> {
        category.name = category.name.trim().to_string();
        if category.name.is_empty() {
            return Err("category name cannot be empty".into());
        }
        category.id = category.id.trim().to_string();
        if category.id.is_empty() {
            let slug: String = category
                .name
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let trimmed = slug.trim_matches('_');
            category.id = if trimmed.is_empty() {
                format!("cat_{}", &Uuid::new_v4().simple().to_string()[..8])
            } else {
                trimmed.to_string()
            };
        }
        category.extensions = normalize_extensions(&category.extensions);
        category.save_dir = category.save_dir.trim().to_string();
        if category.save_dir.is_empty() {
            category.save_dir = category.name.clone();
        }

        self.store
            .upsert_category(&category)
            .map_err(|e| e.to_string())?;
        let updated = self.list_categories();
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::CategoryList {
                categories: updated.clone(),
            },
        ));
        Ok(updated)
    }

    pub fn delete_category(&self, id: &str) -> Result<Vec<CategoryRule>, String> {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return Err("category id cannot be empty".into());
        }
        if trimmed.eq_ignore_ascii_case("general") {
            return Err("cannot delete built-in General category".into());
        }
        let deleted = self
            .store
            .delete_category(trimmed)
            .map_err(|e| e.to_string())?;
        if !deleted {
            return Err(format!("category '{trimmed}' not found"));
        }
        let updated = self.list_categories();
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::CategoryList {
                categories: updated.clone(),
            },
        ));
        Ok(updated)
    }

    /// Resolve a download's category display name and target directory (auto-creating it).
    pub async fn resolve_category_and_dir(&self, filename: &str, task_kind: &str) -> (String, PathBuf) {
        let base_dir = PathBuf::from(self.settings().await.download_dir);
        let categories = self.list_categories();
        let matched = match_category(&categories, filename, task_kind);
        let cat_name = matched
            .map(|c| c.name.clone())
            .unwrap_or_else(|| adm_store::classify_category(filename, task_kind));
        let dir = resolve_category_dir(&base_dir, matched, &cat_name);
        let _ = std::fs::create_dir_all(&dir);
        (cat_name, dir)
    }
}
