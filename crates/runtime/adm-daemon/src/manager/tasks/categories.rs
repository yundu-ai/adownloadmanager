use adm_ipc::{CategoryRule, Envelope, MessageBody};
use adm_store::{
    default_categories, match_category, normalize_domain_patterns, normalize_extensions,
    resolve_category_dir,
};
use std::path::{Path, PathBuf};
use tracing::warn;
use uuid::Uuid;

use crate::manager::DownloadManager;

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
        category.domain_patterns = normalize_domain_patterns(&category.domain_patterns);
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
    pub async fn resolve_category_and_dir(
        &self,
        url: &str,
        filename: &str,
        task_kind: &str,
    ) -> (String, PathBuf) {
        let base_dir = PathBuf::from(self.settings().await.download_dir);
        let categories = self.list_categories();
        let matched = match_category(&categories, url, filename, task_kind);
        let cat_name = matched
            .map(|c| c.name.clone())
            .unwrap_or_else(|| adm_store::classify_category(filename, task_kind));
        let dir = resolve_category_dir(&base_dir, matched, &cat_name);
        let _ = std::fs::create_dir_all(&dir);
        (cat_name, dir)
    }

    pub(crate) async fn resolve_category_and_dir_with_overrides(
        &self,
        url: &str,
        filename: &str,
        task_kind: &str,
        category_override: Option<String>,
        save_dir_override: Option<PathBuf>,
    ) -> (String, PathBuf) {
        match (category_override, save_dir_override) {
            (Some(cat), Some(dir)) => {
                let _ = std::fs::create_dir_all(&dir);
                (cat, dir)
            }
            (None, Some(dir)) => {
                let (cat, _) = self.resolve_category_and_dir(url, filename, task_kind).await;
                let _ = std::fs::create_dir_all(&dir);
                (cat, dir)
            }
            (Some(cat), None) => {
                let base_dir = PathBuf::from(self.settings().await.download_dir);
                let categories = self.list_categories();
                let rule = categories
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(&cat) || c.id.eq_ignore_ascii_case(&cat));
                let dir = resolve_category_dir(&base_dir, rule, &cat);
                let _ = std::fs::create_dir_all(&dir);
                (rule.map(|r| r.name.clone()).unwrap_or(cat), dir)
            }
            (None, None) => self.resolve_category_and_dir(url, filename, task_kind).await,
        }
    }

    /// When `settings.remember_last_category_dir` is enabled and the user confirmed a Download Offer
    /// with an explicit `save_dir` differing from the matched category's current default directory,
    /// persist that new directory back onto the `CategoryRule` and broadcast `CategoryList`.
    pub(crate) async fn maybe_remember_category_dir(
        &self,
        category_key: &str,
        explicit_save_dir: &Path,
    ) {
        let settings = self.settings().await;
        if !settings.remember_last_category_dir {
            return;
        }
        let explicit_str = explicit_save_dir.to_string_lossy().trim().to_string();
        if explicit_str.is_empty() {
            return;
        }
        let categories = self.list_categories();
        let Some(mut rule) = categories
            .into_iter()
            .find(|c| c.name.eq_ignore_ascii_case(category_key) || c.id.eq_ignore_ascii_case(category_key))
        else {
            return;
        };

        let base_dir = PathBuf::from(&settings.download_dir);
        let current_resolved = resolve_category_dir(&base_dir, Some(&rule), &rule.name);
        let explicit_path = Path::new(&explicit_str);
        if explicit_path == Path::new(rule.save_dir.trim()) || explicit_path == current_resolved {
            return;
        }

        rule.save_dir = explicit_str;
        if let Err(e) = self.upsert_category(rule) {
            warn!(category = %category_key, error = %e, "failed to remember category default save_dir");
        }
    }
}
