use std::fs;
use std::path::{Path, PathBuf};

use adm_ipc::{PluginCapability, PluginPermissionsDto, PluginRuntimeKind};
use serde_json::Value;

use crate::discovery::{validate_safe_relative_path, MAX_IMPORT_FILES, MAX_IMPORT_TOTAL_BYTES};
use crate::manifest::{is_valid_plugin_id, PluginManifest};
use crate::runtime::ts::{transpile_typescript, validate_javascript_syntax};
use crate::runtime::wasm::validate_wasm_component;
use crate::schema::{merge_settings_defaults, validate_settings_value, SchemaSuite};
use crate::PluginError;

#[derive(Debug, Clone)]
pub struct ValidationReport {
    pub plugin_dir: PathBuf,
    pub plugin_id: Option<String>,
    pub version: Option<String>,
    pub runtime: Option<PluginRuntimeKind>,
    pub capabilities: Vec<PluginCapability>,
    pub sensitive_permissions: Vec<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Offline validator powered directly by `adm-plugin`'s Draft 2020-12 SchemaSuite, Oxc JS/TS
/// compiler, and Wasmtime Component Model validator (single source of truth with `adm-daemon`).
pub fn validate_plugin_dir(plugin_dir: &Path, strict: bool) -> ValidationReport {
    let resolved_dir = plugin_dir.canonicalize().unwrap_or_else(|_| plugin_dir.to_path_buf());
    let mut report = ValidationReport {
        plugin_dir: resolved_dir.clone(),
        plugin_id: None,
        version: None,
        runtime: None,
        capabilities: Vec::new(),
        sensitive_permissions: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
    };

    if !plugin_dir.is_dir() {
        report.errors.push(format!(
            "Plugin directory does not exist: {}",
            plugin_dir.display()
        ));
        return report;
    }

    let manifest_path = plugin_dir.join("manifest.json");
    match fs::symlink_metadata(&manifest_path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            report
                .errors
                .push("/manifest.json: must be a regular file, not a symlink".to_string());
            return report;
        }
        Ok(meta) if meta.is_file() => {}
        _ => {
            report.errors.push(format!(
                "Missing regular file manifest.json in {}",
                plugin_dir.display()
            ));
            return report;
        }
    }

    let raw_manifest = match fs::read_to_string(&manifest_path) {
        Ok(s) => s,
        Err(e) => {
            report
                .errors
                .push(format!("/manifest.json: failed to read UTF-8 content: {e}"));
            return report;
        }
    };

    let raw_value: Value = match serde_json::from_str(&raw_manifest) {
        Ok(v) => v,
        Err(e) => {
            report
                .errors
                .push(format!("/manifest.json: invalid JSON: {e}"));
            return report;
        }
    };

    if !raw_value.is_object() {
        report
            .errors
            .push("/manifest.json: root must be a JSON object".to_string());
        return report;
    }

    if let Err(PluginError::Validation(errs)) = SchemaSuite::global().validate_manifest(&raw_value)
    {
        report.errors.extend(errs);
    }

    let has_cargo = plugin_dir.join("Cargo.toml").is_file();
    scan_package_files(plugin_dir, has_cargo, &mut report);

    let manifest: PluginManifest = match serde_json::from_value(raw_value) {
        Ok(m) => m,
        Err(e) => {
            if report.errors.is_empty() {
                report
                    .errors
                    .push(format!("/manifest.json: deserialization failed: {e}"));
            }
            return report;
        }
    };

    report.plugin_id = Some(manifest.id.clone());
    report.version = Some(manifest.version.clone());
    report.runtime = Some(manifest.runtime);
    report.capabilities = manifest.capabilities.clone();
    report.sensitive_permissions = summarize_permissions(&manifest.permissions);

    if !is_valid_plugin_id(&manifest.id) {
        report.errors.push(format!(
            "/id: invalid plugin id '{}' (expected dot-separated lowercase kebab-case)",
            manifest.id
        ));
    }

    if let Some(settings_schema) = &manifest.settings_schema {
        let defaults = merge_settings_defaults(Some(settings_schema), &Value::Object(Default::default()));
        if let Err(PluginError::Validation(errs)) =
            validate_settings_value(Some(settings_schema), &defaults)
        {
            for err in errs {
                report
                    .errors
                    .push(format!("/settings_schema defaults {err}"));
            }
        }
    }

    validate_entry_artifact(plugin_dir, &manifest, has_cargo, strict, &mut report);
    report
}

fn scan_package_files(root: &Path, has_cargo: bool, report: &mut ValidationReport) {
    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    let mut saw_cargo_target = false;

    walk_package_dir(
        root,
        root,
        has_cargo,
        &mut file_count,
        &mut total_bytes,
        &mut saw_cargo_target,
        report,
    );

    if saw_cargo_target {
        report.warnings.push(
            "Rust build directory 'target/' present; exclude it when packaging/zipping for ADM."
                .to_string(),
        );
    }
    if file_count > MAX_IMPORT_FILES {
        report.errors.push(format!(
            "package: file count {file_count} exceeds limit of {MAX_IMPORT_FILES}"
        ));
    }
    if total_bytes > MAX_IMPORT_TOTAL_BYTES {
        report.errors.push(format!(
            "package: unpacked size {total_bytes} bytes exceeds 32 MiB limit"
        ));
    }
}

fn walk_package_dir(
    root: &Path,
    dir: &Path,
    has_cargo: bool,
    file_count: &mut usize,
    total_bytes: &mut u64,
    saw_cargo_target: &mut bool,
    report: &mut ValidationReport,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        let rel = path.strip_prefix(root).unwrap_or(&path);
        if has_cargo && rel == Path::new("target") {
            *saw_cargo_target = true;
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            report.errors.push(format!(
                "/{}: symlinks are forbidden inside ADM plugin packages",
                rel.display()
            ));
            continue;
        }
        if meta.is_dir() {
            walk_package_dir(
                root,
                &path,
                has_cargo,
                file_count,
                total_bytes,
                saw_cargo_target,
                report,
            );
        } else if meta.is_file() {
            *file_count += 1;
            *total_bytes = total_bytes.saturating_add(meta.len());
        }
    }
}

fn validate_entry_artifact(
    root: &Path,
    manifest: &PluginManifest,
    has_cargo: bool,
    strict: bool,
    report: &mut ValidationReport,
) {
    if manifest.runtime == PluginRuntimeKind::Declarative {
        if let Some(entry) = manifest.entry.as_deref().filter(|s| !s.is_empty()) {
            report
                .warnings
                .push(format!("Declarative runtime ignores 'entry' ('{entry}')."));
        }
        return;
    }

    if manifest.runtime == PluginRuntimeKind::Sidecar {
        let Some(sc) = manifest.sidecar.as_ref() else {
            report.errors.push(
                "/sidecar: Sidecar runtime requires a 'sidecar' object with 'command'".to_string(),
            );
            return;
        };
        if sc.command.trim().is_empty() {
            report
                .errors
                .push("/sidecar/command: must not be empty".to_string());
        }
        return;
    }

    let Some(entry) = manifest.entry.as_deref().filter(|s| !s.is_empty()) else {
        return;
    };
    let safe_rel = match validate_safe_relative_path(Path::new(entry)) {
        Ok(rel) => rel,
        Err(e) => {
            report.errors.push(format!("/entry: {e}"));
            return;
        }
    };
    let entry_path = root.join(safe_rel);
    if let Ok(meta) = fs::symlink_metadata(&entry_path)
        && meta.file_type().is_symlink()
    {
        report
            .errors
            .push(format!("/entry: '{entry}' must not be a symlink"));
        return;
    }

    match manifest.runtime {
        PluginRuntimeKind::Declarative => {}
        PluginRuntimeKind::Js => {
            let Ok(src) = fs::read_to_string(&entry_path) else {
                report.errors.push(format!(
                    "/entry: JS entry file '{entry}' is missing or not valid UTF-8"
                ));
                return;
            };
            if src.trim().is_empty() {
                report
                    .warnings
                    .push(format!("JS entry '{entry}' is empty."));
                return;
            }
            if let Err(err) = validate_javascript_syntax(entry, &src) {
                report.errors.push(format!("/entry: {err}"));
            }
        }
        PluginRuntimeKind::Ts => {
            let Ok(src) = fs::read_to_string(&entry_path) else {
                report.errors.push(format!(
                    "/entry: TS entry file '{entry}' is missing or not valid UTF-8"
                ));
                return;
            };
            if src.trim().is_empty() {
                report
                    .warnings
                    .push(format!("TS entry '{entry}' is empty."));
                return;
            }
            if let Err(err) = transpile_typescript(entry, &src) {
                report.errors.push(format!("/entry: {err}"));
            }
        }
        PluginRuntimeKind::Wasm => {
            let has_polyglot_build = has_cargo
                || root.join("CMakeLists.txt").is_file()
                || root.join("go.mod").is_file();
            let Ok(bytes) = fs::read(&entry_path) else {
                if has_polyglot_build && !strict {
                    report.warnings.push(format!(
                        "Wasm entry '{entry}' is not compiled yet (source build file detected). \
                         Build the wasm32-wasip2 Component and stage the .wasm binary \
                         before installing into ADM (use --strict to fail on unbuilt Wasm)."
                    ));
                } else {
                    report
                        .errors
                        .push(format!("/entry: Wasm entry file '{entry}' does not exist"));
                }
                return;
            };
            if let Err(err) = validate_wasm_component(&bytes) {
                report.errors.push(format!("/entry: {err}"));
            }
        }
        PluginRuntimeKind::Sidecar => {
            let Some(sc) = manifest.sidecar.as_ref() else {
                report.errors.push(
                    "/sidecar: Sidecar runtime requires a 'sidecar' object with 'command'"
                        .to_string(),
                );
                return;
            };
            if sc.command.trim().is_empty() {
                report
                    .errors
                    .push("/sidecar/command: must not be empty".to_string());
            }
        }
    }
}

fn summarize_permissions(perms: &PluginPermissionsDto) -> Vec<String> {
    let norm = perms.normalized();
    let mut found = Vec::new();
    if let Some(net) = &norm.network {
        found.push(format!("network({} domain(s))", net.domains.len()));
    }
    if norm.fs.is_some() {
        found.push("fs".to_string());
    }
    if let Some(proc_perm) = &norm.process {
        found.push(format!("process({} program(s))", proc_perm.programs.len()));
    }
    if let Some(pub_perm) = &norm.publish {
        found.push(format!("publish({} platform(s))", pub_perm.platforms.len()));
    }
    found
}
