use adm_ipc::{PluginRuntimeKind, PluginSourceKind};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use zip::ZipArchive;

use crate::builtins::builtin_packages;
use crate::manifest::{is_valid_plugin_id, PluginManifest};
use crate::runtime::sidecar::SidecarSpec;
use crate::runtime::ts::transpile_typescript;
use crate::schema::SchemaSuite;
use crate::{PluginError, Result};

pub(crate) const MAX_IMPORT_FILES: usize = 256;
pub(crate) const MAX_IMPORT_TOTAL_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum EntryPayload {
    None,
    JsSource(String),
    WasmBytes(Vec<u8>),
    Sidecar(SidecarSpec),
}

#[derive(Debug, Clone)]
pub struct LoadedPluginPackage {
    pub id: String,
    pub source: PluginSourceKind,
    pub root_dir: Option<PathBuf>,
    pub manifest: Option<PluginManifest>,
    pub entry_payload: EntryPayload,
    pub load_error: Option<String>,
}

/// Discover built-in first-party plugins overlaid with `<plugins_dir>/<plugin-id>/` user plugins.
/// User packages sharing a built-in ID replace the built-in entry and are tagged `UserOverride`.
pub fn discover_plugins(plugins_dir: &Path) -> Vec<LoadedPluginPackage> {
    let mut by_id: BTreeMap<String, LoadedPluginPackage> = BTreeMap::new();

    for pkg in builtin_packages() {
        by_id.insert(pkg.id.clone(), pkg);
    }

    if let Ok(entries) = std::fs::read_dir(plugins_dir) {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let folder_name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if folder_name.starts_with('.') {
                continue;
            }
            let pkg = load_package_from_dir(&dir, PluginSourceKind::User);
            let target_id = pkg.id.clone();
            let source = if by_id
                .get(&target_id)
                .is_some_and(|existing| existing.source == PluginSourceKind::Builtin)
            {
                PluginSourceKind::UserOverride
            } else {
                PluginSourceKind::User
            };
            by_id.insert(target_id, LoadedPluginPackage { source, ..pkg });
        }
    }

    by_id.into_values().collect()
}

pub fn load_package_from_dir(dir: &Path, source: PluginSourceKind) -> LoadedPluginPackage {
    let fallback_id = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "invalid.unknown".to_string());
    let manifest_path = dir.join("manifest.json");
    let raw_manifest = match std::fs::read_to_string(&manifest_path) {
        Ok(s) => s,
        Err(e) => {
            return invalid_package(
                fallback_id,
                source,
                Some(dir.to_path_buf()),
                format!("Failed to read manifest.json: {e}"),
            );
        }
    };
    load_package_from_raw(
        &raw_manifest,
        source,
        Some(dir.to_path_buf()),
        |rel_entry| {
            let safe_rel = validate_safe_relative_path(Path::new(rel_entry))?;
            let entry_path = dir.join(safe_rel);
            std::fs::read(&entry_path).map_err(|e| {
                PluginError::InvalidPackage(format!(
                    "Failed to read entry '{}': {e}",
                    rel_entry
                ))
            })
        },
        fallback_id,
    )
}

pub fn load_package_from_raw<F>(
    manifest_json: &str,
    source: PluginSourceKind,
    root_dir: Option<PathBuf>,
    read_entry: F,
    fallback_id: String,
) -> LoadedPluginPackage
where
    F: FnOnce(&str) -> Result<Vec<u8>>,
{
    let raw_value: Value = match serde_json::from_str(manifest_json) {
        Ok(v) => v,
        Err(e) => {
            return invalid_package(
                fallback_id,
                source,
                root_dir,
                format!("Invalid JSON in manifest.json: {e}"),
            );
        }
    };
    let detected_id = raw_value
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or(fallback_id);

    if let Err(PluginError::Validation(errs)) = SchemaSuite::global().validate_manifest(&raw_value) {
        return invalid_package(
            detected_id,
            source,
            root_dir,
            format!("Manifest schema validation failed: {}", errs.join("; ")),
        );
    }

    let manifest: PluginManifest = match serde_json::from_value(raw_value) {
        Ok(m) => m,
        Err(e) => {
            return invalid_package(
                detected_id,
                source,
                root_dir,
                format!("Manifest deserialization failed: {e}"),
            );
        }
    };

    if !is_valid_plugin_id(&manifest.id) {
        return invalid_package(
            manifest.id.clone(),
            source,
            root_dir,
            format!("Invalid plugin id '{}'", manifest.id),
        );
    }

    let payload = match manifest.runtime {
        PluginRuntimeKind::Declarative => EntryPayload::None,
        PluginRuntimeKind::Js => {
            let entry = manifest.entry.as_deref().unwrap_or("");
            match read_entry(entry) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(src) => EntryPayload::JsSource(src),
                    Err(e) => {
                        return invalid_package(
                            manifest.id,
                            source,
                            root_dir,
                            format!("JS entry '{entry}' is not valid UTF-8: {e}"),
                        );
                    }
                },
                Err(e) => {
                    return invalid_package(manifest.id, source, root_dir, e.to_string());
                }
            }
        }
        PluginRuntimeKind::Ts => {
            let entry = manifest.entry.as_deref().unwrap_or("");
            match read_entry(entry) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(src) => match transpile_typescript(entry, &src) {
                        Ok(js) => EntryPayload::JsSource(js),
                        Err(e) => {
                            return invalid_package(manifest.id, source, root_dir, e.to_string());
                        }
                    },
                    Err(e) => {
                        return invalid_package(
                            manifest.id,
                            source,
                            root_dir,
                            format!("TS entry '{entry}' is not valid UTF-8: {e}"),
                        );
                    }
                },
                Err(e) => {
                    return invalid_package(manifest.id, source, root_dir, e.to_string());
                }
            }
        }
        PluginRuntimeKind::Wasm => {
            let entry = manifest.entry.as_deref().unwrap_or("");
            match read_entry(entry) {
                Ok(bytes) => EntryPayload::WasmBytes(bytes),
                Err(e) => {
                    return invalid_package(manifest.id, source, root_dir, e.to_string());
                }
            }
        }
        PluginRuntimeKind::Sidecar => {
            let Some(sc) = manifest.sidecar.as_ref() else {
                return invalid_package(
                    manifest.id,
                    source,
                    root_dir,
                    "Sidecar runtime requires a 'sidecar' configuration block in manifest.json"
                        .to_string(),
                );
            };
            let command = if let Some(ref root) = root_dir {
                let candidate = root.join(&sc.command);
                if candidate.exists() {
                    candidate.to_string_lossy().to_string()
                } else {
                    sc.command.clone()
                }
            } else {
                sc.command.clone()
            };
            EntryPayload::Sidecar(SidecarSpec {
                command,
                args: sc.args.clone(),
                working_dir: root_dir.clone(),
                env_allowlist: sc.env_allowlist.clone(),
            })
        }
    };

    LoadedPluginPackage {
        id: manifest.id.clone(),
        source,
        root_dir,
        manifest: Some(manifest),
        entry_payload: payload,
        load_error: None,
    }
}

fn invalid_package(
    id: String,
    source: PluginSourceKind,
    root_dir: Option<PathBuf>,
    error: String,
) -> LoadedPluginPackage {
    LoadedPluginPackage {
        id,
        source,
        root_dir,
        manifest: None,
        entry_payload: EntryPayload::None,
        load_error: Some(error),
    }
}

/// Safely import a plugin package from a local directory or `.zip` archive into `plugins_dir/<plugin-id>/`.
/// Validates against path traversal (Zip Slip), manifest Draft 2020-12 Schema, and plugin ID before committing.
pub fn import_plugin_package(
    source_path: &Path,
    plugins_dir: &Path,
    overwrite: bool,
) -> Result<String> {
    if !source_path.exists() {
        return Err(PluginError::InvalidPackage(format!(
            "Import source does not exist: {}",
            source_path.display()
        )));
    }
    std::fs::create_dir_all(plugins_dir)?;

    let staging_name = format!(".import-staging-{}", uuid::Uuid::new_v4());
    let staging_dir = plugins_dir.join(staging_name);
    std::fs::create_dir_all(&staging_dir)?;

    let result = (|| -> Result<String> {
        if source_path.is_dir() {
            let mut count = 0usize;
            let mut total_bytes = 0u64;
            copy_dir_bounded(source_path, &staging_dir, &mut count, &mut total_bytes)?;
        } else {
            extract_zip_safely(source_path, &staging_dir)?;
        }

        let pkg_root = resolve_staged_plugin_root(&staging_dir)?;
        let loaded = load_package_from_dir(&pkg_root, PluginSourceKind::User);
        if let Some(err) = loaded.load_error {
            return Err(PluginError::InvalidPackage(err));
        }
        let manifest = loaded
            .manifest
            .ok_or_else(|| PluginError::InvalidPackage("Missing validated manifest".to_string()))?;
        let plugin_id = manifest.id.clone();

        let target_dir = plugins_dir.join(&plugin_id);
        if target_dir.exists() {
            if !overwrite {
                return Err(PluginError::InvalidPackage(format!(
                    "Plugin '{}' is already installed (set overwrite=true to replace)",
                    plugin_id
                )));
            }
            std::fs::remove_dir_all(&target_dir)?;
        }

        if pkg_root == staging_dir {
            std::fs::rename(&staging_dir, &target_dir)?;
        } else {
            std::fs::rename(&pkg_root, &target_dir)?;
            let _ = std::fs::remove_dir_all(&staging_dir);
        }
        Ok(plugin_id)
    })();

    if result.is_err() && staging_dir.exists() {
        let _ = std::fs::remove_dir_all(&staging_dir);
    }
    result
}

fn resolve_staged_plugin_root(staging_dir: &Path) -> Result<PathBuf> {
    if staging_dir.join("manifest.json").is_file() {
        return Ok(staging_dir.to_path_buf());
    }
    // Support zip archives with a single top-level wrapper folder.
    let mut children: Vec<PathBuf> = std::fs::read_dir(staging_dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy() != "__MACOSX")
                .unwrap_or(false)
        })
        .collect();
    if children.len() == 1 && children[0].is_dir() && children[0].join("manifest.json").is_file() {
        return Ok(children.remove(0));
    }
    Err(PluginError::InvalidPackage(
        "Imported archive or directory must contain manifest.json at root".to_string(),
    ))
}

fn copy_dir_bounded(
    src: &Path,
    dst: &Path,
    count: &mut usize,
    total_bytes: &mut u64,
) -> Result<()> {
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(PluginError::InvalidPackage(
                "Symlinks are forbidden inside plugin packages".to_string(),
            ));
        }
        let name = entry.file_name();
        let target = dst.join(&name);
        if file_type.is_dir() {
            std::fs::create_dir_all(&target)?;
            copy_dir_bounded(&entry.path(), &target, count, total_bytes)?;
        } else if file_type.is_file() {
            *count += 1;
            if *count > MAX_IMPORT_FILES {
                return Err(PluginError::InvalidPackage(
                    "Plugin package exceeds maximum file count".to_string(),
                ));
            }
            let meta = entry.metadata()?;
            *total_bytes = total_bytes.saturating_add(meta.len());
            if *total_bytes > MAX_IMPORT_TOTAL_BYTES {
                return Err(PluginError::InvalidPackage(
                    "Plugin package exceeds maximum size limit (32 MiB)".to_string(),
                ));
            }
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn extract_zip_safely(zip_path: &Path, dest: &Path) -> Result<()> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| PluginError::InvalidPackage(format!("Invalid zip archive: {e}")))?;
    if archive.len() > MAX_IMPORT_FILES {
        return Err(PluginError::InvalidPackage(
            "Zip archive exceeds maximum file count".to_string(),
        ));
    }

    let mut total_bytes = 0u64;
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| PluginError::InvalidPackage(format!("Zip entry error: {e}")))?;
        let raw_name = entry
            .name()
            .map_err(|e| PluginError::InvalidPackage(format!("Invalid zip entry name: {e}")))?
            .into_owned();
        let safe_rel = validate_safe_relative_path(Path::new(&raw_name))?;
        let out_path = dest.join(&safe_rel);

        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)?;
            continue;
        }
        if entry.is_symlink() {
            return Err(PluginError::InvalidPackage(format!(
                "Symlink entry '{}' is forbidden in plugin archives",
                raw_name
            )));
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut buf = Vec::new();
        entry
            .by_ref()
            .take(MAX_IMPORT_TOTAL_BYTES.saturating_sub(total_bytes) + 1)
            .read_to_end(&mut buf)?;
        total_bytes = total_bytes.saturating_add(buf.len() as u64);
        if total_bytes > MAX_IMPORT_TOTAL_BYTES {
            return Err(PluginError::InvalidPackage(
                "Zip archive exceeds maximum unpacked size limit (32 MiB)".to_string(),
            ));
        }
        std::fs::write(&out_path, buf)?;
    }
    Ok(())
}

pub fn validate_safe_relative_path(path: &Path) -> Result<PathBuf> {
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PluginError::InvalidPackage(format!(
                    "Unsafe path traversal detected: '{}'",
                    path.display()
                )));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(PluginError::InvalidPackage(
            "Empty relative path in plugin package".to_string(),
        ));
    }
    Ok(clean)
}
