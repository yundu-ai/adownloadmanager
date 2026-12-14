use std::path::{Path, PathBuf};
use tracing::warn;

use crate::manager::queue::is_active_status;
use crate::manager::task_ops::entry_to_stored_task;
use crate::manager::{DownloadManager, TaskEntry};

impl DownloadManager {
    pub async fn batch_change_save_dir(
        &self,
        task_ids: Vec<String>,
        target_dir: String,
    ) -> Result<usize, String> {
        let dir_trimmed = target_dir.trim();
        if dir_trimmed.is_empty() {
            return Err("target_dir cannot be empty".into());
        }
        let target_path = PathBuf::from(dir_trimmed);
        std::fs::create_dir_all(&target_path).map_err(|e| e.to_string())?;
        let temp_dir = self.temp_download_dir().await;

        let mut moved = 0usize;
        let mut first_err: Option<String> = None;

        for task_id in task_ids {
            let was_active = {
                let guard = self.tasks.read().await;
                guard
                    .get(&task_id)
                    .is_some_and(|e| is_active_status(&e.status.status))
            };
            if was_active {
                self.pause_task_inner(&task_id, false).await;
                for _ in 0..10 {
                    let idle = self
                        .tasks
                        .read()
                        .await
                        .get(&task_id)
                        .is_none_or(|e| e.launch_id == 0 && e.control.is_none());
                    if idle {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }

            let step = {
                let mut guard = self.tasks.write().await;
                match guard.get_mut(&task_id) {
                    None => Err(format!("task '{task_id}' not found")),
                    Some(entry) => {
                        let fname = entry.status.filename.clone();
                        match relocate_entry_output_path(
                            entry,
                            &target_path,
                            &fname,
                            true,
                            temp_dir.as_deref(),
                        ) {
                            Ok(()) => Ok((entry.status.clone(), entry_to_stored_task(entry))),
                            Err(e) => Err(e),
                        }
                    }
                }
            };

            match step {
                Ok((dto, stored)) => {
                    if let Err(e) = self.store.upsert_task(&stored) {
                        warn!(task_id, error = %e, "failed to persist relocated task");
                    }
                    self.broadcast_task_progress(&dto);
                    moved += 1;
                    if was_active {
                        self.resume_task(&task_id).await;
                    }
                }
                Err(err) => {
                    if first_err.is_none() {
                        first_err = Some(err);
                    }
                    if was_active {
                        self.resume_task(&task_id).await;
                    }
                }
            }
        }

        if moved == 0 {
            if let Some(err) = first_err {
                return Err(err);
            }
        }
        Ok(moved)
    }
}

pub(crate) fn relocate_entry_output_path(
    entry: &mut TaskEntry,
    target_dir: &Path,
    new_name: &str,
    allow_conflict_rename: bool,
    temp_dir: Option<&Path>,
) -> Result<(), String> {
    if !target_dir.as_os_str().is_empty() {
        std::fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
    }
    let old_path = PathBuf::from(&entry.status.output_path);
    let mut dest_path = target_dir.join(new_name);
    if old_path == dest_path {
        return Ok(());
    }

    if entry.status.status.starts_with("completed") {
        if old_path.exists() {
            if dest_path.exists() {
                if allow_conflict_rename {
                    let base = dest_path.clone();
                    let mut idx = 1u32;
                    while dest_path.exists() {
                        dest_path = adm_core::numbered_candidate(&base, idx);
                        idx += 1;
                    }
                } else {
                    return Err(format!("target file already exists: {}", dest_path.display()));
                }
            }
            move_file_best_effort(&old_path, &dest_path)?;
        }
    } else {
        let (old_part, old_cp) =
            crate::manager::temp_paths::find_existing_part_and_checkpoint(&old_path, temp_dir);
        let new_part = adm_core::part_path_in_temp(&dest_path, temp_dir);
        let new_cp = adm_core::checkpoint_path_for_part(&new_part);
        if old_part.exists() && old_part != new_part {
            move_file_best_effort(&old_part, &new_part)?;
        }
        if old_cp.exists() && old_cp != new_cp {
            move_file_best_effort(&old_cp, &new_cp)?;
        }
        let temp_work = adm_media::media_work_dir_in_temp(&old_path, temp_dir);
        let old_work = if temp_work.exists() || temp_dir.is_none() {
            temp_work
        } else {
            let legacy = adm_media::default_media_work_dir(&old_path);
            if legacy.exists() { legacy } else { temp_work }
        };
        let new_work = adm_media::media_work_dir_in_temp(&dest_path, temp_dir);
        if old_work.exists() && old_work != new_work {
            move_dir_best_effort(&old_work, &new_work)?;
        }
    }

    if let Some(final_name) = dest_path.file_name().and_then(|n| n.to_str()) {
        entry.status.filename = final_name.to_string();
    } else {
        entry.status.filename = new_name.to_string();
    }
    entry.status.output_path = dest_path.display().to_string();
    entry.explicit_filename = true;
    Ok(())
}

pub(crate) fn move_file_best_effort(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(from);
    Ok(())
}

fn move_dir_best_effort(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir_recursive(from, to)?;
    let _ = std::fs::remove_dir_all(from);
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
