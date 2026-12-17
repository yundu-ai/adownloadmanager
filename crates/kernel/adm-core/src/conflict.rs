use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{AdmError, Result};

/// Strategy for resolving filename collisions when finalizing an `.admpart` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    AutoRename,
    Overwrite,
    Skip,
    Ask,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizeOutcome {
    pub final_path: PathBuf,
    pub skipped: bool,
    pub renamed: bool,
}

/// Outcome of pre-download disk conflict check (executed after probing resolves the final filename
/// and before fetching response body bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrecheckDecision {
    Proceed { target_path: PathBuf },
    Skip { target_path: PathBuf },
    AskConflict { target_path: PathBuf, part_path: PathBuf },
}

/// Pick the first available numbered candidate that collides with neither an existing file nor
/// an in-progress `.admpart` file beside `target_path`.
pub fn pick_unique_target_path(target_path: &Path) -> Result<PathBuf> {
    pick_unique_target_path_in_temp(target_path, None)
}

/// Pick the first available numbered candidate that collides with neither an existing file nor
/// an in-progress `.admpart` file (located in `temp_dir` if configured, else beside `target_path`).
pub fn pick_unique_target_path_in_temp(
    target_path: &Path,
    temp_dir: Option<&Path>,
) -> Result<PathBuf> {
    if !target_path.exists() && !part_path_in_temp(target_path, temp_dir).exists() {
        return Ok(target_path.to_path_buf());
    }
    for idx in 1..=10_000u32 {
        let candidate = numbered_candidate(target_path, idx);
        if !candidate.exists() && !part_path_in_temp(&candidate, temp_dir).exists() {
            return Ok(candidate);
        }
    }
    Err(AdmError::Protocol(format!(
        "exhausted auto-rename attempts for {}",
        target_path.display()
    )))
}

/// Evaluate disk conflict policy after probing and BEFORE downloading response body bytes.
/// When `has_valid_checkpoint` is true, an in-progress resumable download proceeds normally.
pub fn precheck_disk_conflict(
    target_path: &Path,
    policy: ConflictPolicy,
    has_valid_checkpoint: bool,
) -> Result<PrecheckDecision> {
    precheck_disk_conflict_in_temp(target_path, None, policy, has_valid_checkpoint)
}

/// Temp-directory-aware variant of `precheck_disk_conflict`.
pub fn precheck_disk_conflict_in_temp(
    target_path: &Path,
    temp_dir: Option<&Path>,
    policy: ConflictPolicy,
    has_valid_checkpoint: bool,
) -> Result<PrecheckDecision> {
    if has_valid_checkpoint || !target_path.exists() {
        return Ok(PrecheckDecision::Proceed {
            target_path: target_path.to_path_buf(),
        });
    }
    match policy {
        ConflictPolicy::Overwrite => Ok(PrecheckDecision::Proceed {
            target_path: target_path.to_path_buf(),
        }),
        ConflictPolicy::AutoRename => Ok(PrecheckDecision::Proceed {
            target_path: pick_unique_target_path_in_temp(target_path, temp_dir)?,
        }),
        ConflictPolicy::Skip => Ok(PrecheckDecision::Skip {
            target_path: target_path.to_path_buf(),
        }),
        ConflictPolicy::Ask => Ok(PrecheckDecision::AskConflict {
            target_path: target_path.to_path_buf(),
            part_path: part_path_in_temp(target_path, temp_dir),
        }),
    }
}

/// Derive a deterministic, collision-free temp filename stem for `output_path` while preserving
/// its trailing extension (e.g. `<16-hex>_movie.mkv`) so container detection and restart resume
/// both work cleanly inside a shared temporary directory.
pub fn temp_stem_for(output_path: &Path) -> String {
    let raw_key = output_path.to_string_lossy();
    let hash = crate::auth::crypto::sha256_hex(raw_key.as_bytes());
    let prefix = &hash[..16];

    let raw_name = output_path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("download.bin");
    let base_name = raw_name
        .strip_suffix(".admpart")
        .or_else(|| raw_name.strip_suffix(".ADMPART"))
        .unwrap_or(raw_name);
    let safe_name = cap_filename_preserving_ext(base_name, 160);
    format!("{prefix}_{safe_name}")
}

fn cap_filename_preserving_ext(name: &str, max_bytes: usize) -> String {
    if name.len() <= max_bytes {
        return name.to_string();
    }
    match split_stem_and_ext(name) {
        (stem, Some(ext)) if ext.len() + 2 < max_bytes => {
            let budget = max_bytes - ext.len() - 1;
            let trimmed = truncate_utf8(stem, budget);
            format!("{trimmed}.{ext}")
        }
        _ => truncate_utf8(name, max_bytes).to_string(),
    }
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Derive the in-progress temporary `.admpart` path beside `output_path` (zero-copy default).
/// Always appends `.admpart` so targets literally ending in `.admpart` still use a distinct
/// staging file (`test.admpart.admpart`).
pub fn part_path_for(output_path: &Path) -> PathBuf {
    let mut name = output_path.as_os_str().to_os_string();
    name.push(".admpart");
    PathBuf::from(name)
}

/// Derive the in-progress temporary `.admpart` path inside `temp_dir` when configured (non-empty),
/// otherwise beside `output_path`.
pub fn part_path_in_temp(output_path: &Path, temp_dir: Option<&Path>) -> PathBuf {
    let Some(dir) = temp_dir.filter(|p| !p.as_os_str().is_empty()) else {
        return part_path_for(output_path);
    };
    dir.join(format!("{}.admpart", temp_stem_for(output_path)))
}

/// Produce a numbered candidate filename like `archive (1).zip` or `README (2)`.
pub fn numbered_candidate(target_path: &Path, index: u32) -> PathBuf {
    let parent = target_path.parent().unwrap_or_else(|| Path::new(""));
    let fname = target_path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("download");
    let numbered = match split_stem_and_ext(fname) {
        (stem, Some(ext)) => format!("{stem} ({index}).{ext}"),
        (stem, None) => format!("{stem} ({index})"),
    };
    parent.join(numbered)
}

fn split_stem_and_ext(fname: &str) -> (&str, Option<&str>) {
    match fname.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => (stem, Some(ext)),
        _ => (fname, None),
    }
}

fn is_cross_device_err(err: &std::io::Error) -> bool {
    if err.kind() == ErrorKind::CrossesDevices {
        return true;
    }
    #[cfg(unix)]
    if err.raw_os_error() == Some(18) {
        return true;
    }
    #[cfg(windows)]
    if err.raw_os_error() == Some(17) {
        return true;
    }
    false
}

fn sibling_staging_path(dst: &Path) -> PathBuf {
    let mut name = dst.as_os_str().to_os_string();
    name.push(format!(".{}.admpart.moving", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    PathBuf::from(name)
}

fn remove_companion_checkpoint(part_path: &Path) {
    crate::storage::remove_checkpoint_for_part(part_path);
}

/// Same-filesystem atomic move without overwriting an existing destination.
fn same_fs_move_no_clobber(src: &Path, dst: &Path) -> std::io::Result<bool> {
    if dst.exists() {
        return Ok(false);
    }
    match std::fs::hard_link(src, dst) {
        Ok(()) => {
            let _ = std::fs::remove_file(src);
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) if matches!(e.kind(), ErrorKind::Unsupported | ErrorKind::PermissionDenied) => {
            if dst.exists() {
                return Ok(false);
            }
            std::fs::rename(src, dst)?;
            Ok(true)
        }
        Err(e) => Err(e),
    }
}

/// Cross-volume safe move: stream-copy `part_path` into a sibling `.admpart.moving` file next to
/// `dst`, `sync_all`, atomically commit to `dst`, then remove original `part_path` and `.adm.json`.
pub(crate) fn move_via_sibling_staging(
    part_path: &Path,
    dst: &Path,
    allow_replace: bool,
) -> std::io::Result<bool> {
    if !allow_replace && dst.exists() {
        return Ok(false);
    }
    let staging = sibling_staging_path(dst);
    let copy_res = (|| -> std::io::Result<()> {
        let mut reader = File::open(part_path)?;
        let mut writer = File::create(&staging)?;
        std::io::copy(&mut reader, &mut writer)?;
        writer.sync_all()?;
        Ok(())
    })();
    if let Err(e) = copy_res {
        let _ = std::fs::remove_file(&staging);
        return Err(e);
    }

    let committed = if allow_replace {
        match std::fs::rename(&staging, dst) {
            Ok(()) => true,
            Err(_) => {
                if dst.exists() {
                    if let Err(rm_err) = std::fs::remove_file(dst) {
                        let _ = std::fs::remove_file(&staging);
                        return Err(rm_err);
                    }
                }
                if let Err(re) = std::fs::rename(&staging, dst) {
                    let _ = std::fs::remove_file(&staging);
                    return Err(re);
                }
                true
            }
        }
    } else {
        match same_fs_move_no_clobber(&staging, dst) {
            Ok(true) => true,
            Ok(false) => {
                let _ = std::fs::remove_file(&staging);
                return Ok(false);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&staging);
                return Err(e);
            }
        }
    };

    if committed {
        let _ = std::fs::remove_file(part_path);
        remove_companion_checkpoint(part_path);
    }
    Ok(committed)
}

/// Atomically link/move `part_path` to `dst` without overwriting an existing file.
/// Falls back to sibling staging copy on cross-device moves (`EXDEV`).
/// Returns `Ok(true)` on success, `Ok(false)` if `dst` already exists.
fn move_no_clobber(part_path: &Path, dst: &Path) -> std::io::Result<bool> {
    if dst.exists() {
        return Ok(false);
    }
    match std::fs::hard_link(part_path, dst) {
        Ok(()) => {
            let _ = std::fs::remove_file(part_path);
            remove_companion_checkpoint(part_path);
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e)
            if is_cross_device_err(&e)
                || matches!(e.kind(), ErrorKind::Unsupported | ErrorKind::PermissionDenied) =>
        {
            if dst.exists() {
                return Ok(false);
            }
            match std::fs::rename(part_path, dst) {
                Ok(()) => {
                    remove_companion_checkpoint(part_path);
                    Ok(true)
                }
                Err(re) if is_cross_device_err(&re) => {
                    move_via_sibling_staging(part_path, dst, false)
                }
                Err(re) => Err(re),
            }
        }
        Err(e) => Err(e),
    }
}

fn rename_replace(part_path: &Path, dst: &Path) -> std::io::Result<()> {
    match std::fs::rename(part_path, dst) {
        Ok(()) => {
            remove_companion_checkpoint(part_path);
            Ok(())
        }
        Err(e) if is_cross_device_err(&e) => {
            move_via_sibling_staging(part_path, dst, true)?;
            Ok(())
        }
        Err(e) if dst.exists() => {
            // Probe same-volume move onto a non-existent sibling before touching existing `dst`
            // so a cross-volume Windows move never deletes `dst` before staging finishes.
            let staging = sibling_staging_path(dst);
            match std::fs::rename(part_path, &staging) {
                Ok(()) => {
                    if let Err(rm_err) = std::fs::remove_file(dst) {
                        let _ = std::fs::rename(&staging, part_path);
                        return Err(rm_err);
                    }
                    std::fs::rename(&staging, dst)?;
                    remove_companion_checkpoint(part_path);
                    Ok(())
                }
                Err(re) if is_cross_device_err(&re) => {
                    move_via_sibling_staging(part_path, dst, true)?;
                    Ok(())
                }
                Err(_) => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}

/// Atomically finalize `part_path` into `target_path` according to `policy`.
/// Handles cross-filesystem moves via sibling staging + `sync_all` + atomic rename, and cleans up
/// both `part_path` and its companion `.adm.json` checkpoint on completion or skip.
/// Caller MUST drop any open file handle to `part_path` before calling this function (required on Windows).
pub fn finalize_part_file(
    part_path: &Path,
    target_path: &Path,
    policy: ConflictPolicy,
) -> Result<FinalizeOutcome> {
    if let Some(parent) = target_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    if part_path == target_path {
        remove_companion_checkpoint(part_path);
        return Ok(FinalizeOutcome {
            final_path: target_path.to_path_buf(),
            skipped: false,
            renamed: false,
        });
    }

    match policy {
        ConflictPolicy::AutoRename => {
            if move_no_clobber(part_path, target_path)? {
                return Ok(FinalizeOutcome {
                    final_path: target_path.to_path_buf(),
                    skipped: false,
                    renamed: false,
                });
            }
            for idx in 1..=10_000u32 {
                let candidate = numbered_candidate(target_path, idx);
                if move_no_clobber(part_path, &candidate)? {
                    return Ok(FinalizeOutcome {
                        final_path: candidate,
                        skipped: false,
                        renamed: true,
                    });
                }
            }
            Err(AdmError::Protocol(format!(
                "exhausted auto-rename attempts for {}",
                target_path.display()
            )))
        }
        ConflictPolicy::Overwrite => {
            rename_replace(part_path, target_path)?;
            Ok(FinalizeOutcome {
                final_path: target_path.to_path_buf(),
                skipped: false,
                renamed: false,
            })
        }
        ConflictPolicy::Skip => {
            if move_no_clobber(part_path, target_path)? {
                Ok(FinalizeOutcome {
                    final_path: target_path.to_path_buf(),
                    skipped: false,
                    renamed: false,
                })
            } else {
                let _ = std::fs::remove_file(part_path);
                remove_companion_checkpoint(part_path);
                Ok(FinalizeOutcome {
                    final_path: target_path.to_path_buf(),
                    skipped: true,
                    renamed: false,
                })
            }
        }
        ConflictPolicy::Ask => {
            if move_no_clobber(part_path, target_path)? {
                Ok(FinalizeOutcome {
                    final_path: target_path.to_path_buf(),
                    skipped: false,
                    renamed: false,
                })
            } else {
                Err(AdmError::FileConflict {
                    target: target_path.to_path_buf(),
                    part_path: part_path.to_path_buf(),
                })
            }
        }
    }
}

#[cfg(test)]
#[path = "conflict_tests.rs"]
mod tests;
