use std::path::{Path, PathBuf};

use crate::manager::DownloadManager;

/// Normalize `AppSettings.temp_download_dir` into an optional non-empty `PathBuf`.
pub(crate) fn configured_temp_dir(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

impl DownloadManager {
    pub(crate) async fn temp_download_dir(&self) -> Option<PathBuf> {
        configured_temp_dir(&self.settings().await.temp_download_dir)
    }
}

/// Remove `.admpart`, `.admpart.adm.json`, and `.admmedia/` temporary artifacts for `output_path`.
/// Cleans both the configured `temp_dir` location and any legacy sibling paths beside `output_path`.
pub(crate) fn remove_task_temp_artifacts(output_path: &Path, temp_dir: Option<&Path>) {
    let part = adm_core::part_path_in_temp(output_path, temp_dir);
    let cp = adm_core::checkpoint_path_for_part(&part);
    let work = adm_media::media_work_dir_in_temp(output_path, temp_dir);
    let _ = std::fs::remove_file(&cp);
    let _ = std::fs::remove_file(&part);
    let _ = std::fs::remove_dir_all(&work);

    if temp_dir.is_some_and(|p| !p.as_os_str().is_empty()) {
        let legacy_part = adm_core::part_path_for(output_path);
        let legacy_cp = adm_core::checkpoint_path_for(output_path);
        let legacy_work = adm_media::default_media_work_dir(output_path);
        let _ = std::fs::remove_file(legacy_cp);
        let _ = std::fs::remove_file(legacy_part);
        let _ = std::fs::remove_dir_all(legacy_work);
    }
}

/// Locate the active `.admpart` and `.admpart.adm.json` paths for `output_path`, preferring
/// `temp_dir` when configured and falling back to legacy sibling paths if present on disk.
pub(crate) fn find_existing_part_and_checkpoint(
    output_path: &Path,
    temp_dir: Option<&Path>,
) -> (PathBuf, PathBuf) {
    let part = adm_core::part_path_in_temp(output_path, temp_dir);
    let cp = adm_core::checkpoint_path_for_part(&part);
    if part.exists() || cp.exists() || temp_dir.is_none_or(|p| p.as_os_str().is_empty()) {
        return (part, cp);
    }
    let legacy_part = adm_core::part_path_for(output_path);
    let legacy_cp = adm_core::checkpoint_path_for(output_path);
    if legacy_part.exists() || legacy_cp.exists() {
        return (legacy_part, legacy_cp);
    }
    (part, cp)
}

/// Returns true if an in-progress `.admpart` exists either in `temp_dir` or beside `output_path`.
pub(crate) fn has_existing_part_artifact(output_path: &Path, temp_dir: Option<&Path>) -> bool {
    if adm_core::part_path_in_temp(output_path, temp_dir).exists() {
        return true;
    }
    temp_dir.is_some_and(|p| !p.as_os_str().is_empty())
        && adm_core::part_path_for(output_path).exists()
}
