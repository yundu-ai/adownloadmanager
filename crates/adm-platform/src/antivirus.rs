use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::setup::TargetOs;

/// Auto-detected local antivirus CLI scanner preset compatible with `[File]` placeholder expansion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntivirusPreset {
    pub id: String,
    pub name: String,
    pub executable_path: PathBuf,
    pub args_template: String,
}

/// Detect installed antivirus CLI scanners on the current operating system.
pub fn detect_antivirus_presets_real() -> Vec<AntivirusPreset> {
    #[cfg(target_os = "windows")]
    {
        let mut dirs = Vec::new();
        for key in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
            if let Some(val) = std::env::var_os(key) {
                let p = PathBuf::from(val);
                if !p.as_os_str().is_empty() && !dirs.contains(&p) {
                    dirs.push(p);
                }
            }
        }
        for fallback in [
            r"C:\Program Files",
            r"C:\Program Files (x86)",
            r"C:\ProgramData",
        ] {
            let p = PathBuf::from(fallback);
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }
        detect_antivirus_presets_in_dirs(TargetOs::Windows, &dirs)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut dirs = Vec::new();
        if let Some(path_var) = std::env::var_os("PATH") {
            for p in std::env::split_paths(&path_var) {
                if !p.as_os_str().is_empty() && !dirs.contains(&p) {
                    dirs.push(p);
                }
            }
        }
        for std_dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
            let p = PathBuf::from(std_dir);
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }
        detect_antivirus_presets_in_dirs(TargetOs::current(), &dirs)
    }
}

/// Pure testable preset detector scanning `search_dirs` for well-known scanners for `target_os`.
pub fn detect_antivirus_presets_in_dirs(
    target_os: TargetOs,
    search_dirs: &[PathBuf],
) -> Vec<AntivirusPreset> {
    let mut presets = Vec::new();
    let mut seen_ids: HashSet<&'static str> = HashSet::new();

    match target_os {
        TargetOs::Windows => {
            if let Some(defender) = find_windows_defender(search_dirs) {
                if seen_ids.insert("windows_defender") {
                    presets.push(AntivirusPreset {
                        id: "windows_defender".into(),
                        name: "Windows Defender".into(),
                        executable_path: defender,
                        args_template: "-Scan -ScanType 3 -File \"[File]\"".into(),
                    });
                }
            }
            if let Some(avast) = find_first_existing(
                search_dirs,
                &["Avast Software/Avast/ashCmd.exe", "Avast/ashCmd.exe"],
            ) {
                if seen_ids.insert("avast") {
                    presets.push(AntivirusPreset {
                        id: "avast".into(),
                        name: "Avast Antivirus".into(),
                        executable_path: avast,
                        args_template: "\"[File]\"".into(),
                    });
                }
            }
            if let Some(avg) = find_first_existing(
                search_dirs,
                &["AVG/Antivirus/ashCmd.exe", "AVG/AVG/ashCmd.exe"],
            ) {
                if seen_ids.insert("avg") {
                    presets.push(AntivirusPreset {
                        id: "avg".into(),
                        name: "AVG Antivirus".into(),
                        executable_path: avg,
                        args_template: "\"[File]\"".into(),
                    });
                }
            }
        }
        TargetOs::MacOs | TargetOs::Linux => {
            for (id, name, bin) in [
                ("clamdscan", "ClamAV Daemon (clamdscan)", "clamdscan"),
                ("clamscan", "ClamAV (clamscan)", "clamscan"),
            ] {
                if let Some(found) = find_first_existing(search_dirs, &[bin]) {
                    if seen_ids.insert(id) {
                        presets.push(AntivirusPreset {
                            id: id.into(),
                            name: name.into(),
                            executable_path: found,
                            args_template: "--no-summary \"[File]\"".into(),
                        });
                    }
                }
            }
        }
    }

    presets
}

fn find_windows_defender(search_dirs: &[PathBuf]) -> Option<PathBuf> {
    // Prefer versioned Defender Platform folder if present, then standard Windows Defender path.
    let mut platform_candidates: Vec<PathBuf> = Vec::new();
    for base in search_dirs {
        let plat_dir = base.join("Microsoft").join("Windows Defender").join("Platform");
        if let Ok(entries) = std::fs::read_dir(&plat_dir) {
            for entry in entries.flatten() {
                let exe = entry.path().join("MpCmdRun.exe");
                if is_existing_file(&exe) {
                    platform_candidates.push(exe);
                }
            }
        }
    }
    if !platform_candidates.is_empty() {
        platform_candidates.sort();
        return platform_candidates.pop();
    }
    find_first_existing(
        search_dirs,
        &["Windows Defender/MpCmdRun.exe", "MpCmdRun.exe"],
    )
}

fn find_first_existing(search_dirs: &[PathBuf], rel_candidates: &[&str]) -> Option<PathBuf> {
    for rel in rel_candidates {
        for base in search_dirs {
            let mut path = base.clone();
            for part in rel.split('/') {
                path.push(part);
            }
            if is_existing_file(&path) {
                return Some(path);
            }
        }
    }
    None
}

fn is_existing_file(path: &Path) -> bool {
    path.is_file()
}
