use std::path::{Path, PathBuf};
use tracing::warn;

use super::{DesktopUiPrefs, PREFS_FILENAME};

pub fn prefs_file_path() -> PathBuf {
    adm_platform::data_dir().join(PREFS_FILENAME)
}

pub fn load_from_path(path: &Path) -> DesktopUiPrefs {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return DesktopUiPrefs::default();
    };
    match serde_json::from_str::<DesktopUiPrefs>(&raw) {
        Ok(prefs) => prefs,
        Err(e) => {
            warn!(path = %path.display(), error = %e, "corrupt desktop UI prefs; falling back to defaults");
            DesktopUiPrefs::default()
        }
    }
}

pub fn save_to_path(path: &Path, prefs: &DesktopUiPrefs) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(prefs)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_prefs() -> DesktopUiPrefs {
    load_from_path(&prefs_file_path())
}

pub fn save_prefs(prefs: &DesktopUiPrefs) {
    let path = prefs_file_path();
    if let Err(e) = save_to_path(&path, prefs) {
        warn!(path = %path.display(), error = %e, "failed to persist desktop UI prefs");
    }
}
