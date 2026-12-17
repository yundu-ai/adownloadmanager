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
fn temp_part_path_is_deterministic_collision_free_and_preserves_extension() {
    let tmp = Path::new("/tmp/adm_staging");
    let a = Path::new("/downloads/Video/movie.mkv");
    let b = Path::new("/downloads/Other/movie.mkv");

    // Empty / None temp_dir preserves zero-copy sibling path.
    assert_eq!(part_path_in_temp(a, None), PathBuf::from("/downloads/Video/movie.mkv.admpart"));
    assert_eq!(
        part_path_in_temp(a, Some(Path::new(""))),
        PathBuf::from("/downloads/Video/movie.mkv.admpart")
    );

    let pa1 = part_path_in_temp(a, Some(tmp));
    let pa2 = part_path_in_temp(a, Some(tmp));
    let pb = part_path_in_temp(b, Some(tmp));

    assert_eq!(pa1, pa2, "temp part path must be deterministic across restarts");
    assert_ne!(pa1, pb, "same filename in different target dirs must not collide in temp_dir");
    assert_eq!(pa1.parent(), Some(tmp));
    assert!(
        pa1.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".mkv.admpart")),
        "extension before .admpart must be preserved for remux format detection: {}",
        pa1.display()
    );

    // Extremely long filename stays under 220 bytes and preserves extension.
    let long_name = format!("{}.webm", "a".repeat(240));
    let long_target = PathBuf::from("/downloads").join(long_name);
    let long_part = part_path_in_temp(&long_target, Some(tmp));
    let fname = long_part.file_name().unwrap().to_str().unwrap();
    assert!(fname.len() < 220, "capped temp filename too long: {}", fname.len());
    assert!(fname.ends_with(".webm.admpart"), "must keep extension: {fname}");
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
fn finalize_cross_directory_and_sibling_staging_cleans_part_and_checkpoint() {
    let tmp = temp_dir("cross_tmp");
    let dst_dir = temp_dir("cross_dst");
    let target = dst_dir.join("archive.zip");
    let part = part_path_in_temp(&target, Some(&tmp));
    let cp = crate::storage::checkpoint_path_for_part(&part);

    // Direct cross-directory finalize cleans both .admpart and companion .adm.json
    std::fs::write(&part, b"zip-payload-v1").unwrap();
    std::fs::write(&cp, b"{}").unwrap();
    let out = finalize_part_file(&part, &target, ConflictPolicy::AutoRename).unwrap();
    assert_eq!(out.final_path, target);
    assert_eq!(std::fs::read(&target).unwrap(), b"zip-payload-v1");
    assert!(!part.exists());
    assert!(!cp.exists());

    // Explicit sibling staging fallback: no-clobber returns Ok(false) and preserves existing & part
    let part2 = part_path_in_temp(&target, Some(&tmp));
    let cp2 = crate::storage::checkpoint_path_for_part(&part2);
    std::fs::write(&part2, b"zip-payload-v2").unwrap();
    std::fs::write(&cp2, b"{}").unwrap();
    assert!(!move_via_sibling_staging(&part2, &target, false).unwrap());
    assert_eq!(std::fs::read(&target).unwrap(), b"zip-payload-v1");
    assert!(part2.exists());
    assert!(cp2.exists());

    // Explicit sibling staging fallback: allow_replace = true replaces target and removes temp files
    assert!(move_via_sibling_staging(&part2, &target, true).unwrap());
    assert_eq!(std::fs::read(&target).unwrap(), b"zip-payload-v2");
    assert!(!part2.exists());
    assert!(!cp2.exists());

    // Verify no leftover .admpart.moving staging files remain in dst_dir
    let leftover: Vec<_> = std::fs::read_dir(&dst_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".admpart.moving"))
        .collect();
    assert!(leftover.is_empty(), "leftover staging files: {leftover:?}");

    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn precheck_disk_conflict_evaluates_all_policies_and_respects_temp_dir_and_checkpoint() {
    let dir = temp_dir("precheck");
    let tmp = temp_dir("precheck_tmp");
    let target = dir.join("archive.zip");
    std::fs::write(&target, b"existing").unwrap();

    assert_eq!(
        precheck_disk_conflict(&target, ConflictPolicy::Skip, false).unwrap(),
        PrecheckDecision::Skip {
            target_path: target.clone()
        }
    );
    assert_eq!(
        precheck_disk_conflict_in_temp(&target, Some(&tmp), ConflictPolicy::Ask, false).unwrap(),
        PrecheckDecision::AskConflict {
            target_path: target.clone(),
            part_path: part_path_in_temp(&target, Some(&tmp)),
        }
    );

    // Put an in-progress .admpart for `archive (1).zip` inside temp_dir; AutoRename must skip to (2).
    let cand1 = dir.join("archive (1).zip");
    std::fs::write(part_path_in_temp(&cand1, Some(&tmp)), b"in-flight").unwrap();
    assert_eq!(
        precheck_disk_conflict_in_temp(&target, Some(&tmp), ConflictPolicy::AutoRename, false)
            .unwrap(),
        PrecheckDecision::Proceed {
            target_path: dir.join("archive (2).zip"),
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
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn target_ending_in_admpart_uses_distinct_part_path_and_finalizes_safely() {
    let dir = temp_dir("admpart_suffix");

    for policy in [ConflictPolicy::Skip, ConflictPolicy::AutoRename, ConflictPolicy::Ask] {
        let target = dir.join(format!("fresh_{policy:?}.admpart"));
        let part = part_path_for(&target);
        assert_ne!(part, target, "part path must be distinct from .admpart target");
        std::fs::write(&part, b"fresh-payload").unwrap();

        let out = finalize_part_file(&part, &target, policy).unwrap();
        assert!(!out.skipped, "fresh .admpart target must not be skipped under {policy:?}");
        assert!(!out.renamed, "fresh .admpart target must not be renamed under {policy:?}");
        assert_eq!(out.final_path, target);
        assert_eq!(std::fs::read(&target).unwrap(), b"fresh-payload");
        assert!(!part.exists());
    }

    // Defensive check: if a caller explicitly passes part_path == target_path, Skip must NOT delete it.
    let same = dir.join("already_in_place.admpart");
    std::fs::write(&same, b"keep-me").unwrap();
    let out = finalize_part_file(&same, &same, ConflictPolicy::Skip).unwrap();
    assert!(!out.skipped);
    assert_eq!(std::fs::read(&same).unwrap(), b"keep-me");

    let _ = std::fs::remove_dir_all(&dir);
}
