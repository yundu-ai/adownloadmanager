mod builtin;
mod loader;
mod schema;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};

pub use builtin::DEFAULT_LOCALE_CODE;
pub use loader::LocaleInfo;
pub use schema::Strings;

use loader::LocaleStore;

static STORE: LazyLock<RwLock<LocaleStore>> = LazyLock::new(|| {
    let dir = external_locales_dir();
    RwLock::new(LocaleStore::load(Some(&dir)))
});

static REVISION: AtomicU64 = AtomicU64::new(1);

/// Resolve external custom language packs directory (`ADM_LOCALES_DIR` override or OS data dir).
pub fn external_locales_dir() -> PathBuf {
    if let Some(override_dir) = std::env::var_os("ADM_LOCALES_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(override_dir);
    }
    adm_platform::locales_dir()
}

/// Reload built-in and external custom JSON language packs from disk.
pub fn reload() -> u64 {
    let dir = external_locales_dir();
    let fresh = LocaleStore::load(Some(&dir));
    if let Ok(mut guard) = STORE.write() {
        *guard = fresh;
    }
    REVISION.fetch_add(1, Ordering::Relaxed) + 1
}

pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

pub fn available_locales() -> Vec<LocaleInfo> {
    STORE
        .read()
        .map(|s| s.available_locales())
        .unwrap_or_default()
}

pub fn resolve_code(code: &str) -> String {
    STORE
        .read()
        .map(|s| s.resolve_entry(code).info.code.clone())
        .unwrap_or_else(|_| DEFAULT_LOCALE_CODE.to_string())
}

pub fn display_name(code: &str) -> String {
    STORE
        .read()
        .map(|s| s.resolve_entry(code).info.display_name.clone())
        .unwrap_or_else(|_| code.to_string())
}

pub fn tr(code: &str) -> Arc<Strings> {
    STORE
        .read()
        .expect("i18n store lock poisoned")
        .resolve_entry(code)
        .strings
        .clone()
}

pub fn translate_category(lang: &str, cat: &str) -> String {
    let s = tr(lang);
    match cat {
        "Video" => s.common.cat_video.clone(),
        "Music" => s.common.cat_music.clone(),
        "Compressed" => s.common.cat_compressed.clone(),
        "Programs" => s.common.cat_programs.clone(),
        "Documents" => s.common.cat_documents.clone(),
        "General" => s.common.cat_general.clone(),
        custom => custom.to_string(),
    }
}

pub fn translate_status(lang: &str, status: &str) -> String {
    let c = &tr(lang).common;
    match status {
        "queued" => c.status_queued.clone(),
        "downloading" => c.status_downloading.clone(),
        "paused" => c.status_paused.clone(),
        "completed" => c.status_completed.clone(),
        "skipped" => c.status_skipped.clone(),
        "conflict" => c.status_conflict.clone(),
        "remuxing" => c.status_remuxing.clone(),
        "fetching manifest" => c.status_fetching_manifest.clone(),
        s if s.starts_with("completed (") => s.replacen("completed", &c.status_completed_prefix, 1),
        s if s.starts_with("downloading (") => {
            s.replacen("downloading", &c.status_downloading_prefix, 1)
        }
        s if s.starts_with("failed:") => s.replacen("failed:", &c.status_failed_prefix, 1),
        other => other.to_string(),
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
