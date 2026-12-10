use serde::{Deserialize, Serialize};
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
/// an in-progress `.admpart` file.
pub fn pick_unique_target_path(target_path: &Path) -> Result<PathBuf> {
    if !target_path.exists() && !part_path_for(target_path).exists() {
        return Ok(target_path.to_path_buf());
    }
    for idx in 1..=10_000u32 {
        let candidate = numbered_candidate(target_path, idx);
        if !candidate.exists() && !part_path_for(&candidate).exists() {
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
            target_path: pick_unique_target_path(target_path)?,
        }),
        ConflictPolicy::Skip => Ok(PrecheckDecision::Skip {
            target_path: target_path.to_path_buf(),
        }),
        ConflictPolicy::Ask => Ok(PrecheckDecision::AskConflict {
            target_path: target_path.to_path_buf(),
            part_path: part_path_for(target_path),
        }),
    }
}

/// Derive the in-progress temporary `.admpart` path for a target output path.
pub fn part_path_for(output_path: &Path) -> PathBuf {
    if output_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("admpart"))
    {
        return output_path.to_path_buf();
    }
    let mut name = output_path.as_os_str().to_os_string();
    name.push(".admpart");
    PathBuf::from(name)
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

/// Atomically link `part_path` to `dst` without overwriting an existing file.
/// Returns `Ok(true)` on success, `Ok(false)` if `dst` already exists.
fn move_no_clobber(part_path: &Path, dst: &Path) -> std::io::Result<bool> {
    if dst.exists() {
        return Ok(false);
    }
    match std::fs::hard_link(part_path, dst) {
        Ok(()) => {
            let _ = std::fs::remove_file(part_path);
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::Unsupported | ErrorKind::PermissionDenied | ErrorKind::CrossesDevices
            ) =>
        {
            if dst.exists() {
                return Ok(false);
            }
            std::fs::rename(part_path, dst)?;
            Ok(true)
        }
        Err(e) => Err(e),
    }
}

fn rename_replace(part_path: &Path, dst: &Path) -> std::io::Result<()> {
    if std::fs::rename(part_path, dst).is_err() {
        if dst.exists() {
            std::fs::remove_file(dst)?;
        }
        std::fs::rename(part_path, dst)?;
    }
    Ok(())
}

/// Atomically finalize `part_path` into `target_path` according to `policy`.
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
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "adm_conflict_{tag}_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn numbered_candidate_handles_extensions_and_dotfiles() {
        assert_eq!(
            numbered_candidate(Path::new("/a/archive.zip"), 1),
            PathBuf::from("/a/archive (1).zip")
        );
        assert_eq!(
            numbered_candidate(Path::new("/a/README"), 2),
            PathBuf::from("/a/README (2)")
        );
        assert_eq!(
            numbered_candidate(Path::new("/a/.gitignore"), 1),
            PathBuf::from("/a/.gitignore (1)")
        );
    }

    #[test]
    fn finalize_auto_rename_overwrite_skip_and_ask() {
        let dir = temp_dir("policies");
        let target = dir.join("doc.pdf");
        std::fs::write(&target, b"original").unwrap();

        // AutoRename -> doc (1).pdf
        let part1 = part_path_for(&target);
        std::fs::write(&part1, b"v1").unwrap();
        let out1 = finalize_part_file(&part1, &target, ConflictPolicy::AutoRename).unwrap();
        assert!(out1.renamed);
        assert!(!out1.skipped);
        assert_eq!(out1.final_path, dir.join("doc (1).pdf"));
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
        assert_eq!(std::fs::read(&out1.final_path).unwrap(), b"v1");
        assert!(!part1.exists());

        // AutoRename again -> doc (2).pdf
        let part2 = part_path_for(&target);
        std::fs::write(&part2, b"v2").unwrap();
        let out2 = finalize_part_file(&part2, &target, ConflictPolicy::AutoRename).unwrap();
        assert_eq!(out2.final_path, dir.join("doc (2).pdf"));

        // Skip -> removes part, keeps original
        let part3 = part_path_for(&target);
        std::fs::write(&part3, b"v3").unwrap();
        let out3 = finalize_part_file(&part3, &target, ConflictPolicy::Skip).unwrap();
        assert!(out3.skipped);
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
        assert!(!part3.exists());

        // Ask -> returns FileConflict and keeps both original & part
        let part4 = part_path_for(&target);
        std::fs::write(&part4, b"v4").unwrap();
        let err = finalize_part_file(&part4, &target, ConflictPolicy::Ask).unwrap_err();
        assert!(matches!(err, AdmError::FileConflict { .. }));
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
        assert!(part4.exists());

        // Overwrite -> replaces original with part4
        let out5 = finalize_part_file(&part4, &target, ConflictPolicy::Overwrite).unwrap();
        assert!(!out5.skipped);
        assert!(!out5.renamed);
        assert_eq!(std::fs::read(&target).unwrap(), b"v4");
        assert!(!part4.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn precheck_disk_conflict_evaluates_all_policies_and_respects_resume_checkpoint() {
        let dir = temp_dir("precheck");
        let target = dir.join("archive.zip");
        std::fs::write(&target, b"existing").unwrap();

        assert_eq!(
            precheck_disk_conflict(&target, ConflictPolicy::Skip, false).unwrap(),
            PrecheckDecision::Skip {
                target_path: target.clone()
            }
        );
        assert_eq!(
            precheck_disk_conflict(&target, ConflictPolicy::Ask, false).unwrap(),
            PrecheckDecision::AskConflict {
                target_path: target.clone(),
                part_path: part_path_for(&target),
            }
        );
        assert_eq!(
            precheck_disk_conflict(&target, ConflictPolicy::AutoRename, false).unwrap(),
            PrecheckDecision::Proceed {
                target_path: dir.join("archive (1).zip"),
            }
        );
        assert_eq!(
            precheck_disk_conflict(&target, ConflictPolicy::Overwrite, false).unwrap(),
            PrecheckDecision::Proceed {
                target_path: target.clone(),
            }
        );
        // Active valid partial resume checkpoint bypasses pre-download Skip/Ask halt.
        assert_eq!(
            precheck_disk_conflict(&target, ConflictPolicy::Ask, true).unwrap(),
            PrecheckDecision::Proceed {
                target_path: target.clone(),
            }
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
