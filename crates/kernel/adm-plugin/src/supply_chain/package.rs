use crate::manifest::PluginManifest;
use crate::supply_chain::spdx::{
    generate_sbom, render_sbom_json, validate_spdx_expression, SpdxDocument, SpdxError,
    SpdxFileEntry, SpdxPackageInput, SPDX_VERSION_2_3,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

pub const ADMPKG_EXTENSION: &str = "admpkg";
pub const SBOM_FILENAME: &str = "sbom.spdx.json";
pub const INTEGRITY_FILENAME: &str = "INTEGRITY.sha256";
pub const MAX_PACKAGE_FILES: usize = 256;
pub const MAX_PACKAGE_UNPACKED_BYTES: u64 = 32 * 1024 * 1024;
const EXCLUDED_DIRS: &[&str] = &["target", "node_modules", ".git", "__MACOSX"];
const EXCLUDED_FILES: &[&str] = &[".DS_Store"];
const UNIX_SYMLINK_MODE_MASK: u32 = 0o170000;
const UNIX_SYMLINK_MODE_VALUE: u32 = 0o120000;

#[derive(Debug, Error)]
pub enum PackageError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Zip archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("SPDX error: {0}")]
    Spdx(#[from] SpdxError),
    #[error("Plugin package is missing manifest.json")]
    MissingManifest,
    #[error("Invalid plugin manifest: {0}")]
    InvalidManifest(String),
    #[error("Unsafe path traversal detected in archive entry: '{0}'")]
    PathTraversal(String),
    #[error("Symlink entry is forbidden in plugin package: '{0}'")]
    SymlinkForbidden(String),
    #[error("Package exceeds maximum file count ({count} > {max})")]
    TooManyFiles { count: usize, max: usize },
    #[error("Package exceeds maximum unpacked size ({bytes} > {max} bytes)")]
    PackageTooLarge { bytes: u64, max: u64 },
    #[error("Package is missing required {INTEGRITY_FILENAME}")]
    MissingIntegrityFile,
    #[error("Package is missing required {SBOM_FILENAME}")]
    MissingSbomFile,
    #[error("Invalid SPDX SBOM document: {0}")]
    InvalidSbom(String),
    #[error("Malformed line in {INTEGRITY_FILENAME}: '{0}'")]
    InvalidIntegrityLine(String),
    #[error("Integrity SHA-256 mismatch for '{path}': expected {expected}, got {actual}")]
    IntegrityMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("Archive contains file not listed in {INTEGRITY_FILENAME}: '{0}'")]
    UnlistedFile(String),
    #[error("File listed in {INTEGRITY_FILENAME} is missing from archive: '{0}'")]
    MissingListedFile(String),
}

#[derive(Debug, Clone)]
pub struct PackOptions {
    pub license: String,
    pub created_rfc3339: Option<String>,
    pub extra_excludes: Vec<String>,
}

impl Default for PackOptions {
    fn default() -> Self {
        Self {
            license: "MIT".to_string(),
            created_rfc3339: None,
            extra_excludes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackReport {
    pub output_path: PathBuf,
    pub plugin_id: String,
    pub version: String,
    pub file_count: usize,
    pub package_size: u64,
    pub package_sha256: String,
    pub sbom_sha256: String,
    pub integrity_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifyLimits {
    pub max_files: usize,
    pub max_unpacked_bytes: u64,
}

impl Default for VerifyLimits {
    fn default() -> Self {
        Self {
            max_files: MAX_PACKAGE_FILES,
            max_unpacked_bytes: MAX_PACKAGE_UNPACKED_BYTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyPackageReport {
    pub plugin_id: String,
    pub version: String,
    pub file_count: usize,
    pub unpacked_bytes: u64,
    pub package_sha256: String,
    pub verified_files: BTreeMap<String, String>,
}

/// Compute lowercase hex SHA-256 digest of a byte slice.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Deterministically pack a plugin directory into a `.admpkg` Zip archive.
///
/// Guarantees byte-for-byte reproducibility by sorting entries lexicographically,
/// pinning Zip modification timestamps to 1980-01-01T00:00:00, excluding build/VCS
/// directories (`target/`, `node_modules/`, `.git/`), and embedding `sbom.spdx.json`
/// plus `INTEGRITY.sha256`.
pub fn pack_admpkg(
    source_dir: &Path,
    output_path: &Path,
    options: &PackOptions,
) -> Result<PackReport, PackageError> {
    validate_spdx_expression(&options.license)?;

    let manifest_path = source_dir.join("manifest.json");
    if !manifest_path.is_file() {
        return Err(PackageError::MissingManifest);
    }
    let manifest_raw = std::fs::read_to_string(&manifest_path)?;
    let manifest: PluginManifest = serde_json::from_str(&manifest_raw)
        .map_err(|e| PackageError::InvalidManifest(e.to_string()))?;
    if manifest.id.trim().is_empty() || manifest.version.trim().is_empty() {
        return Err(PackageError::InvalidManifest(
            "manifest.id and manifest.version must be non-empty".to_string(),
        ));
    }

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total_bytes = 0u64;
    collect_source_files(
        source_dir,
        source_dir,
        &options.extra_excludes,
        &mut files,
        &mut total_bytes,
    )?;

    let sbom_entries: Vec<SpdxFileEntry> = files
        .iter()
        .map(|(rel_path, content)| SpdxFileEntry {
            relative_path: rel_path.clone(),
            sha256: sha256_hex(content),
        })
        .collect();

    let sbom_doc = generate_sbom(&SpdxPackageInput {
        plugin_id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        license: options.license.clone(),
        author: manifest.author.clone(),
        homepage: manifest.homepage.clone(),
        created_rfc3339: options.created_rfc3339.clone(),
        files: sbom_entries,
    })?;
    let sbom_bytes = render_sbom_json(&sbom_doc)?.into_bytes();
    let sbom_sha256 = sha256_hex(&sbom_bytes);
    files.insert(SBOM_FILENAME.to_string(), sbom_bytes);

    let integrity_text = format_integrity_manifest(&files);
    let integrity_bytes = integrity_text.into_bytes();
    let integrity_sha256 = sha256_hex(&integrity_bytes);
    files.insert(INTEGRITY_FILENAME.to_string(), integrity_bytes);

    if files.len() > MAX_PACKAGE_FILES {
        return Err(PackageError::TooManyFiles {
            count: files.len(),
            max: MAX_PACKAGE_FILES,
        });
    }

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let fixed_dt = DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0)
        .expect("1980-01-01T00:00:00 is a valid DOS Zip timestamp");
    let zip_opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(fixed_dt)
        .unix_permissions(0o644);

    let out_file = File::create(output_path)?;
    let mut writer = ZipWriter::new(out_file);
    for (rel_path, content) in &files {
        writer.start_file(rel_path, zip_opts)?;
        writer.write_all(content)?;
    }
    writer.finish()?;

    let pkg_bytes = std::fs::read(output_path)?;
    let package_sha256 = sha256_hex(&pkg_bytes);

    Ok(PackReport {
        output_path: output_path.to_path_buf(),
        plugin_id: manifest.id,
        version: manifest.version,
        file_count: files.len(),
        package_size: pkg_bytes.len() as u64,
        package_sha256,
        sbom_sha256,
        integrity_sha256,
    })
}

/// Verify an `.admpkg` Zip archive against path traversal, symlinks, file count/size limits,
/// SPDX SBOM validity, and `INTEGRITY.sha256` completeness.
pub fn verify_admpkg(
    package_path: &Path,
    limits: &VerifyLimits,
) -> Result<VerifyPackageReport, PackageError> {
    let raw_archive_bytes = std::fs::read(package_path)?;
    let package_sha256 = sha256_hex(&raw_archive_bytes);

    let cursor = std::io::Cursor::new(raw_archive_bytes);
    let mut archive = ZipArchive::new(cursor)?;
    if archive.len() > limits.max_files {
        return Err(PackageError::TooManyFiles {
            count: archive.len(),
            max: limits.max_files,
        });
    }

    let mut hashes: BTreeMap<String, String> = BTreeMap::new();
    let mut manifest_bytes: Option<Vec<u8>> = None;
    let mut sbom_bytes: Option<Vec<u8>> = None;
    let mut integrity_bytes: Option<Vec<u8>> = None;
    let mut unpacked_bytes = 0u64;
    let mut file_count = 0usize;

    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx)?;
        let raw_name = entry.name()?.into_owned();
        let normalized = normalize_archive_entry_path(&raw_name)?;

        let is_unix_symlink = entry
            .unix_mode()
            .is_some_and(|m| (m & UNIX_SYMLINK_MODE_MASK) == UNIX_SYMLINK_MODE_VALUE);
        if entry.is_symlink() || is_unix_symlink {
            return Err(PackageError::SymlinkForbidden(raw_name));
        }
        if entry.is_dir() {
            continue;
        }

        file_count += 1;
        if file_count > limits.max_files {
            return Err(PackageError::TooManyFiles {
                count: file_count,
                max: limits.max_files,
            });
        }

        let remaining = limits.max_unpacked_bytes.saturating_sub(unpacked_bytes);
        let mut buf = Vec::new();
        entry.by_ref().take(remaining + 1).read_to_end(&mut buf)?;
        unpacked_bytes = unpacked_bytes.saturating_add(buf.len() as u64);
        if unpacked_bytes > limits.max_unpacked_bytes {
            return Err(PackageError::PackageTooLarge {
                bytes: unpacked_bytes,
                max: limits.max_unpacked_bytes,
            });
        }

        let digest = sha256_hex(&buf);
        match normalized.as_str() {
            "manifest.json" => manifest_bytes = Some(buf),
            SBOM_FILENAME => sbom_bytes = Some(buf),
            INTEGRITY_FILENAME => integrity_bytes = Some(buf),
            _ => {}
        }
        hashes.insert(normalized, digest);
    }

    let manifest_raw = manifest_bytes.ok_or(PackageError::MissingManifest)?;
    let manifest: PluginManifest = serde_json::from_slice(&manifest_raw)
        .map_err(|e| PackageError::InvalidManifest(e.to_string()))?;

    let sbom_raw = sbom_bytes.ok_or(PackageError::MissingSbomFile)?;
    let sbom_doc: SpdxDocument = serde_json::from_slice(&sbom_raw)
        .map_err(|e| PackageError::InvalidSbom(e.to_string()))?;
    if sbom_doc.spdx_version != SPDX_VERSION_2_3 {
        return Err(PackageError::InvalidSbom(format!(
            "expected spdxVersion '{SPDX_VERSION_2_3}', got '{}'",
            sbom_doc.spdx_version
        )));
    }

    let integrity_raw = integrity_bytes.ok_or(PackageError::MissingIntegrityFile)?;
    let integrity_str = String::from_utf8(integrity_raw)
        .map_err(|e| PackageError::InvalidIntegrityLine(e.to_string()))?;
    let expected_map = parse_integrity_manifest(&integrity_str)?;

    let mut actual_without_integrity = hashes;
    actual_without_integrity.remove(INTEGRITY_FILENAME);

    let expected_keys: BTreeSet<&String> = expected_map.keys().collect();
    for actual_path in actual_without_integrity.keys() {
        if !expected_keys.contains(actual_path) {
            return Err(PackageError::UnlistedFile(actual_path.clone()));
        }
    }

    for (path, expected_digest) in &expected_map {
        let Some(actual_digest) = actual_without_integrity.get(path) else {
            return Err(PackageError::MissingListedFile(path.clone()));
        };
        if !actual_digest.eq_ignore_ascii_case(expected_digest) {
            return Err(PackageError::IntegrityMismatch {
                path: path.clone(),
                expected: expected_digest.clone(),
                actual: actual_digest.clone(),
            });
        }
    }

    Ok(VerifyPackageReport {
        plugin_id: manifest.id,
        version: manifest.version,
        file_count,
        unpacked_bytes,
        package_sha256,
        verified_files: actual_without_integrity,
    })
}

/// Format an `INTEGRITY.sha256` manifest (`<sha256>  <rel_path>\n`) in deterministic sorted order.
pub fn format_integrity_manifest(files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut out = String::new();
    for (rel_path, content) in files {
        if rel_path == INTEGRITY_FILENAME {
            continue;
        }
        out.push_str(&sha256_hex(content));
        out.push_str("  ");
        out.push_str(rel_path);
        out.push('\n');
    }
    out
}

/// Parse an `INTEGRITY.sha256` manifest into a `path -> sha256` map.
pub fn parse_integrity_manifest(text: &str) -> Result<BTreeMap<String, String>, PackageError> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((hash, rel_path)) = trimmed.split_once("  ") else {
            return Err(PackageError::InvalidIntegrityLine(line.to_string()));
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(PackageError::InvalidIntegrityLine(line.to_string()));
        }
        let normalized = normalize_archive_entry_path(rel_path)?;
        map.insert(normalized, hash.to_ascii_lowercase());
    }
    Ok(map)
}

fn collect_source_files(
    root: &Path,
    current: &Path,
    extra_excludes: &[String],
    out: &mut BTreeMap<String, Vec<u8>>,
    total_bytes: &mut u64,
) -> Result<(), PackageError> {
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(current)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let file_type = entry.file_type()?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        if file_type.is_symlink() {
            return Err(PackageError::SymlinkForbidden(path.display().to_string()));
        }

        if file_type.is_dir() {
            if EXCLUDED_DIRS.contains(&name.as_str())
                || extra_excludes.iter().any(|ex| ex == &name)
            {
                continue;
            }
            collect_source_files(root, &path, extra_excludes, out, total_bytes)?;
            continue;
        }

        if !file_type.is_file() {
            continue;
        }
        if EXCLUDED_FILES.contains(&name.as_str())
            || extra_excludes.iter().any(|ex| ex == &name)
        {
            continue;
        }

        let rel = path
            .strip_prefix(root)
            .map_err(|_| PackageError::PathTraversal(path.display().to_string()))?;
        let rel_posix = path_to_posix(rel)?;
        if rel_posix == SBOM_FILENAME || rel_posix == INTEGRITY_FILENAME {
            continue;
        }

        let bytes = std::fs::read(&path)?;
        *total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        if *total_bytes > MAX_PACKAGE_UNPACKED_BYTES {
            return Err(PackageError::PackageTooLarge {
                bytes: *total_bytes,
                max: MAX_PACKAGE_UNPACKED_BYTES,
            });
        }
        if out.len() + 1 > MAX_PACKAGE_FILES {
            return Err(PackageError::TooManyFiles {
                count: out.len() + 1,
                max: MAX_PACKAGE_FILES,
            });
        }
        out.insert(rel_posix, bytes);
    }
    Ok(())
}

fn path_to_posix(path: &Path) -> Result<String, PackageError> {
    let mut parts = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PackageError::PathTraversal(path.display().to_string()));
            }
        }
    }
    if parts.is_empty() {
        return Err(PackageError::PathTraversal(path.display().to_string()));
    }
    Ok(parts.join("/"))
}

fn normalize_archive_entry_path(raw: &str) -> Result<String, PackageError> {
    if raw.is_empty() || raw.starts_with('/') || raw.contains('\\') || raw.contains('\0') {
        return Err(PackageError::PathTraversal(raw.to_string()));
    }
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(PackageError::PathTraversal(raw.to_string()));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PackageError::PathTraversal(raw.to_string()));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}
