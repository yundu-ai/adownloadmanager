use adm_ipc::{PluginPermissionsDto, PluginSourceKind, PluginStatus};
use adm_store::StoredPluginState;
use std::path::{Component, Path, PathBuf};
use url::Url;

use crate::manifest::{matches_host_pattern, permissions_hash};
use crate::{PluginError, Result};

/// Evaluate effective activation status from plugin source, declared permissions, and stored user state.
///
/// State machine:
/// - Invalid manifest/load -> `Invalid`
/// - Builtin or zero sensitive permissions -> default `Active` unless explicitly disabled
/// - Third-party declaring sensitive permissions -> `PendingApproval` until current permission set
///   (exact hash or superset) is approved; any newly added sensitive permission reverts to `PendingApproval`.
pub fn evaluate_plugin_status(
    source: PluginSourceKind,
    declared: &PluginPermissionsDto,
    stored: Option<&StoredPluginState>,
) -> (PluginStatus, bool, bool, Option<PluginPermissionsDto>) {
    let normalized = declared.normalized();
    let sensitive = normalized.has_sensitive_permissions();
    let approved_perms = stored
        .filter(|s| s.approved_permissions_hash.is_some())
        .and_then(|s| serde_json::from_str::<PluginPermissionsDto>(&s.approved_permissions_json).ok())
        .map(|p| p.normalized());

    if !sensitive || source == PluginSourceKind::Builtin {
        let enabled = stored.map(|s| s.enabled).unwrap_or(true);
        let status = if enabled {
            PluginStatus::Active
        } else {
            PluginStatus::Disabled
        };
        return (status, enabled, false, approved_perms);
    }

    let current_hash = permissions_hash(&normalized);
    let approved_ok = stored
        .and_then(|s| s.approved_permissions_hash.as_deref())
        .is_some_and(|h| h == current_hash)
        || approved_perms
            .as_ref()
            .is_some_and(|ap| permissions_cover(ap, &normalized));

    if !approved_ok {
        return (PluginStatus::PendingApproval, false, true, approved_perms);
    }

    let enabled = stored.map(|s| s.enabled).unwrap_or(true);
    let status = if enabled {
        PluginStatus::Active
    } else {
        PluginStatus::Disabled
    };
    (status, enabled, false, approved_perms)
}

/// Returns true when `approved` grants every sensitive permission requested by `required`.
pub fn permissions_cover(
    approved: &PluginPermissionsDto,
    required: &PluginPermissionsDto,
) -> bool {
    if let Some(req_net) = &required.network {
        let Some(app_net) = &approved.network else {
            return false;
        };
        for domain in &req_net.domains {
            if !app_net
                .domains
                .iter()
                .any(|allowed| matches_host_pattern(domain, allowed) || allowed == domain)
            {
                return false;
            }
        }
    }
    if let Some(req_fs) = &required.fs {
        let app_fs = approved.fs.as_ref();
        if req_fs.plugin_data && !app_fs.is_some_and(|f| f.plugin_data) {
            return false;
        }
        if req_fs.download_artifacts && !app_fs.is_some_and(|f| f.download_artifacts) {
            return false;
        }
    }
    if let Some(req_proc) = &required.process {
        let Some(app_proc) = &approved.process else {
            return false;
        };
        for prog in &req_proc.programs {
            if !app_proc.programs.iter().any(|p| p == prog) {
                return false;
            }
        }
    }
    if let Some(req_pub) = &required.publish {
        let Some(app_pub) = &approved.publish else {
            return false;
        };
        for plat in &req_pub.platforms {
            if !app_pub.platforms.iter().any(|p| p == plat) {
                return false;
            }
        }
    }
    true
}

/// Runtime capability permission guard enforced on every host bridge call.
#[derive(Debug, Clone)]
pub struct PermissionGuard {
    pub plugin_id: String,
    pub granted: PluginPermissionsDto,
    pub data_root: PathBuf,
    pub plugin_data_dir: PathBuf,
    pub allowed_artifact_dirs: Vec<PathBuf>,
}

impl PermissionGuard {
    pub fn check_network_url(&self, raw_url: &str) -> Result<Url> {
        let parsed = Url::parse(raw_url)
            .map_err(|e| PluginError::PermissionDenied(format!("invalid URL '{raw_url}': {e}")))?;
        match parsed.scheme() {
            "http" | "https" => {}
            other => {
                return Err(PluginError::PermissionDenied(format!(
                    "disallowed URL scheme '{other}'"
                )));
            }
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| PluginError::PermissionDenied("URL has no host".to_string()))?;
        let allowed = self
            .granted
            .network
            .as_ref()
            .map(|n| n.domains.as_slice())
            .unwrap_or(&[]);
        if allowed.iter().any(|pat| matches_host_pattern(host, pat)) {
            Ok(parsed)
        } else {
            Err(PluginError::PermissionDenied(format!(
                "network access to host '{host}' is not permitted for plugin '{}'",
                self.plugin_id
            )))
        }
    }

    /// Validate and canonicalize a filesystem path against approved scopes while blocking
    /// path traversal, sibling plugin data directories, and ADM credential/database directories.
    pub fn resolve_allowed_fs_path(&self, raw_path: &str, for_write: bool) -> Result<PathBuf> {
        let Some(fs_perm) = &self.granted.fs else {
            return Err(PluginError::PermissionDenied(format!(
                "filesystem access is not permitted for plugin '{}'",
                self.plugin_id
            )));
        };
        if !fs_perm.plugin_data && !fs_perm.download_artifacts {
            return Err(PluginError::PermissionDenied(format!(
                "filesystem access is not permitted for plugin '{}'",
                self.plugin_id
            )));
        }
        let req_path = Path::new(raw_path);
        if req_path
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(PluginError::PermissionDenied(
                "parent directory traversal ('..') is forbidden".to_string(),
            ));
        }

        // Relative paths resolve inside this plugin's private data directory.
        let candidate = if req_path.is_absolute() {
            req_path.to_path_buf()
        } else if fs_perm.plugin_data {
            std::fs::create_dir_all(&self.plugin_data_dir)?;
            self.plugin_data_dir.join(req_path)
        } else {
            return Err(PluginError::PermissionDenied(
                "relative fs paths require fs.plugin_data permission".to_string(),
            ));
        };

        let resolved = canonicalize_allowing_new_leaf(&candidate, for_write)?;

        // Never allow accessing ADM credential directories (`publish/accounts`), SQLite DB, or IPC token.
        if self.is_protected_adm_path(&resolved) {
            return Err(PluginError::PermissionDenied(
                "access to ADM credentials, database, or IPC token is strictly forbidden"
                    .to_string(),
            ));
        }

        if fs_perm.plugin_data {
            let _ = std::fs::create_dir_all(&self.plugin_data_dir);
            if let Ok(canon_data) = std::fs::canonicalize(&self.plugin_data_dir) {
                if resolved.starts_with(&canon_data) {
                    return Ok(resolved);
                }
            }
        }

        if fs_perm.download_artifacts {
            for dir in &self.allowed_artifact_dirs {
                if let Ok(canon_dir) = std::fs::canonicalize(dir) {
                    if resolved.starts_with(&canon_dir) {
                        return Ok(resolved);
                    }
                }
            }
        }

        Err(PluginError::PermissionDenied(format!(
            "path '{}' is outside permitted filesystem scopes for plugin '{}'",
            raw_path, self.plugin_id
        )))
    }

    pub fn check_process_program(&self, program: &str) -> Result<()> {
        let trimmed = program.trim();
        if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
            return Err(PluginError::PermissionDenied(
                "process program must be an allowlisted executable name without path separators"
                    .to_string(),
            ));
        }
        let allowed = self
            .granted
            .process
            .as_ref()
            .map(|p| p.programs.as_slice())
            .unwrap_or(&[]);
        if allowed.iter().any(|p| p == trimmed) {
            Ok(())
        } else {
            Err(PluginError::PermissionDenied(format!(
                "process execution of '{trimmed}' is not permitted for plugin '{}'",
                self.plugin_id
            )))
        }
    }

    fn is_protected_adm_path(&self, resolved: &Path) -> bool {
        let Ok(canon_root) = std::fs::canonicalize(&self.data_root) else {
            return false;
        };
        if !resolved.starts_with(&canon_root) {
            return false;
        }
        let rel = resolved.strip_prefix(&canon_root).unwrap_or(resolved);
        let Some(first) = rel.components().next() else {
            return true;
        };
        let name = first.as_os_str().to_string_lossy().to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "publish" | "ipc_token" | "adm.db" | "adm.db-wal" | "adm.db-shm"
        ) || name.ends_with(".db")
            || name.ends_with(".sqlite")
        {
            return true;
        }
        // Block accessing another plugin's private data directory.
        if name == "plugin_data" {
            let mut comps = rel.components();
            let _ = comps.next();
            if let Some(second) = comps.next() {
                if second.as_os_str().to_string_lossy() != self.plugin_id {
                    return true;
                }
            } else {
                return true;
            }
        }
        false
    }
}

fn canonicalize_allowing_new_leaf(path: &Path, for_write: bool) -> Result<PathBuf> {
    if path.exists() {
        return Ok(std::fs::canonicalize(path)?);
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(PluginError::PermissionDenied(
                "dangling symlink target is not permitted".to_string(),
            ));
        }
    }
    if !for_write {
        return Err(PluginError::PermissionDenied(format!(
            "file does not exist: {}",
            path.display()
        )));
    }
    let parent = path.parent().ok_or_else(|| {
        PluginError::PermissionDenied("target path has no parent directory".to_string())
    })?;
    let file_name = path.file_name().ok_or_else(|| {
        PluginError::PermissionDenied("target path has no filename".to_string())
    })?;
    if !parent.exists() {
        return Err(PluginError::PermissionDenied(format!(
            "parent directory does not exist: {}",
            parent.display()
        )));
    }
    let canon_parent = std::fs::canonicalize(parent)?;
    Ok(canon_parent.join(file_name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use adm_ipc::PluginFsPermissionDto;

    #[cfg(unix)]
    #[test]
    fn rejects_dangling_symlink_write_escape() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let data_root = tmp.path().join("data");
        let plugin_data_dir = data_root.join("plugin_data").join("community.test");
        let outside_dir = tmp.path().join("outside");
        std::fs::create_dir_all(&plugin_data_dir).unwrap();
        std::fs::create_dir_all(&outside_dir).unwrap();

        let outside_target = outside_dir.join("escaped.txt");
        let dangling_link = plugin_data_dir.join("escape_link.txt");
        symlink(&outside_target, &dangling_link).unwrap();

        let guard = PermissionGuard {
            plugin_id: "community.test".to_string(),
            granted: PluginPermissionsDto {
                fs: Some(PluginFsPermissionDto {
                    plugin_data: true,
                    download_artifacts: false,
                }),
                ..Default::default()
            },
            data_root,
            plugin_data_dir,
            allowed_artifact_dirs: Vec::new(),
        };

        let err = guard
            .resolve_allowed_fs_path("escape_link.txt", true)
            .expect_err("dangling symlink must be rejected");
        assert!(
            matches!(err, PluginError::PermissionDenied(ref msg) if msg.contains("dangling symlink")),
            "unexpected error: {err:?}"
        );
        assert!(!outside_target.exists());
    }
}
