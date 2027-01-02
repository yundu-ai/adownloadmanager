use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use thiserror::Error;

pub const TUF_SNAPSHOT_META_KEY: &str = "snapshot.json";
pub const TUF_TARGETS_META_KEY: &str = "targets.json";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TufError {
    #[error("Failed to parse TUF metadata JSON: {0}")]
    InvalidJson(String),
    #[error("Invalid TUF role type: expected '{expected}', got '{actual}'")]
    InvalidRole { expected: &'static str, actual: String },
    #[error("TUF version rollback detected for '{role}': trusted v{trusted_version}, received v{received_version}")]
    VersionRollback {
        role: &'static str,
        trusted_version: u64,
        received_version: u64,
    },
    #[error("TUF version mismatch for '{role}': parent references v{expected_version}, metadata has v{actual_version}")]
    VersionMismatch {
        role: &'static str,
        expected_version: u64,
        actual_version: u64,
    },
    #[error("TUF metadata '{role}' expired at {expires} (now: {now})")]
    MetadataExpired {
        role: &'static str,
        expires: String,
        now: String,
    },
    #[error("Invalid RFC 3339 UTC timestamp: '{0}'")]
    InvalidTimestamp(String),
    #[error("Missing metadata reference '{child}' inside '{parent}'")]
    MissingMetadataReference {
        parent: &'static str,
        child: &'static str,
    },
    #[error("Missing sha256 hash for '{0}'")]
    MissingSha256(String),
    #[error("SHA-256 hash mismatch for '{target}': expected {expected}, got {actual}")]
    HashMismatch {
        target: String,
        expected: String,
        actual: String,
    },
    #[error("Length mismatch for '{target}': expected {expected} bytes, got {actual} bytes")]
    LengthMismatch {
        target: String,
        expected: u64,
        actual: u64,
    },
    #[error("Target '{0}' not found in TUF targets metadata")]
    TargetNotFound(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufSignature {
    pub keyid: String,
    pub sig: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufSigned<T> {
    pub signed: T,
    #[serde(default)]
    pub signatures: Vec<TufSignature>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufKeyVal {
    pub public: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufKey {
    pub keytype: String,
    pub scheme: String,
    pub keyval: TufKeyVal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufRoleMeta {
    pub keyids: Vec<String>,
    pub threshold: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufRoot {
    #[serde(rename = "_type")]
    pub role_type: String,
    pub spec_version: String,
    pub version: u64,
    pub expires: String,
    #[serde(default = "default_true")]
    pub consistent_snapshot: bool,
    pub keys: BTreeMap<String, TufKey>,
    pub roles: BTreeMap<String, TufRoleMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufMetaFile {
    pub version: u64,
    #[serde(default)]
    pub length: Option<u64>,
    #[serde(default)]
    pub hashes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufTimestamp {
    #[serde(rename = "_type")]
    pub role_type: String,
    pub spec_version: String,
    pub version: u64,
    pub expires: String,
    pub meta: BTreeMap<String, TufMetaFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufSnapshot {
    #[serde(rename = "_type")]
    pub role_type: String,
    pub spec_version: String,
    pub version: u64,
    pub expires: String,
    pub meta: BTreeMap<String, TufMetaFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TufTargetDescription {
    pub length: u64,
    pub hashes: BTreeMap<String, String>,
    #[serde(default)]
    pub custom: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TufTargets {
    #[serde(rename = "_type")]
    pub role_type: String,
    pub spec_version: String,
    pub version: u64,
    pub expires: String,
    pub targets: BTreeMap<String, TufTargetDescription>,
}

/// Persisted anti-rollback watermark for verified TUF metadata versions.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufTrustedState {
    pub root_version: u64,
    pub timestamp_version: u64,
    pub snapshot_version: u64,
    pub targets_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TufVerifiedTarget {
    pub target_path: String,
    pub length: u64,
    pub sha256: String,
    pub updated_state: TufTrustedState,
}

fn default_true() -> bool {
    true
}

/// Parse an RFC 3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) into a comparable tuple.
pub fn parse_rfc3339_utc(ts: &str) -> Result<(u32, u32, u32, u32, u32, u32), TufError> {
    let trimmed = ts.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
    {
        return Err(TufError::InvalidTimestamp(ts.to_string()));
    }
    let parse_part = |s: &str| {
        s.parse::<u32>()
            .map_err(|_| TufError::InvalidTimestamp(ts.to_string()))
    };
    let year = parse_part(&trimmed[0..4])?;
    let month = parse_part(&trimmed[5..7])?;
    let day = parse_part(&trimmed[8..10])?;
    let hour = parse_part(&trimmed[11..13])?;
    let minute = parse_part(&trimmed[14..16])?;
    let second = parse_part(&trimmed[17..19])?;

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(TufError::InvalidTimestamp(ts.to_string()));
    }
    Ok((year, month, day, hour, minute, second))
}

fn check_role_and_expiry(
    expected_role: &'static str,
    actual_role: &str,
    expires: &str,
    now_rfc3339: &str,
) -> Result<(), TufError> {
    if actual_role != expected_role {
        return Err(TufError::InvalidRole {
            expected: expected_role,
            actual: actual_role.to_string(),
        });
    }
    let exp = parse_rfc3339_utc(expires)?;
    let now = parse_rfc3339_utc(now_rfc3339)?;
    if exp <= now {
        return Err(TufError::MetadataExpired {
            role: expected_role,
            expires: expires.to_string(),
            now: now_rfc3339.to_string(),
        });
    }
    Ok(())
}

fn check_no_rollback(
    role: &'static str,
    trusted_version: u64,
    received_version: u64,
) -> Result<(), TufError> {
    if received_version < trusted_version {
        return Err(TufError::VersionRollback {
            role,
            trusted_version,
            received_version,
        });
    }
    Ok(())
}

fn verify_bytes_meta(
    label: &str,
    bytes: &[u8],
    expected_len: Option<u64>,
    hashes: &BTreeMap<String, String>,
    require_sha256: bool,
) -> Result<Option<String>, TufError> {
    if let Some(len) = expected_len {
        let actual_len = bytes.len() as u64;
        if actual_len != len {
            return Err(TufError::LengthMismatch {
                target: label.to_string(),
                expected: len,
                actual: actual_len,
            });
        }
    }

    if let Some(expected_hash) = hashes.get("sha256") {
        let actual_hash = compute_sha256_hex(bytes);
        if !actual_hash.eq_ignore_ascii_case(expected_hash.trim()) {
            return Err(TufError::HashMismatch {
                target: label.to_string(),
                expected: expected_hash.to_ascii_lowercase(),
                actual: actual_hash,
            });
        }
        return Ok(Some(actual_hash));
    }

    if require_sha256 {
        return Err(TufError::MissingSha256(label.to_string()));
    }
    Ok(None)
}

fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Validate a TUF Root metadata object against expiration and anti-rollback state.
pub fn verify_tuf_root(
    root: &TufRoot,
    trusted: &TufTrustedState,
    now_rfc3339: &str,
) -> Result<(), TufError> {
    check_role_and_expiry("root", &root.role_type, &root.expires, now_rfc3339)?;
    check_no_rollback("root", trusted.root_version, root.version)?;
    for required_role in ["root", "timestamp", "snapshot", "targets"] {
        if !root.roles.contains_key(required_role) {
            return Err(TufError::MissingMetadataReference {
                parent: "root",
                child: required_role,
            });
        }
    }
    Ok(())
}

/// Verify the full TUF metadata chain (`root` -> `timestamp` -> `snapshot` -> `targets`),
/// enforcing expiry, anti-rollback monotonicity, version alignment, and SHA-256 hash chains.
pub fn verify_tuf_chain(
    root: &TufRoot,
    timestamp_raw: &[u8],
    snapshot_raw: &[u8],
    targets_raw: &[u8],
    trusted: &TufTrustedState,
    now_rfc3339: &str,
) -> Result<(TufTargets, TufTrustedState), TufError> {
    verify_tuf_root(root, trusted, now_rfc3339)?;

    let timestamp: TufTimestamp = serde_json::from_slice(timestamp_raw)
        .map_err(|e| TufError::InvalidJson(format!("timestamp.json: {e}")))?;
    check_role_and_expiry(
        "timestamp",
        &timestamp.role_type,
        &timestamp.expires,
        now_rfc3339,
    )?;
    check_no_rollback("timestamp", trusted.timestamp_version, timestamp.version)?;

    let snap_ref = timestamp
        .meta
        .get(TUF_SNAPSHOT_META_KEY)
        .ok_or(TufError::MissingMetadataReference {
            parent: "timestamp",
            child: TUF_SNAPSHOT_META_KEY,
        })?;
    verify_bytes_meta(
        TUF_SNAPSHOT_META_KEY,
        snapshot_raw,
        snap_ref.length,
        &snap_ref.hashes,
        false,
    )?;

    let snapshot: TufSnapshot = serde_json::from_slice(snapshot_raw)
        .map_err(|e| TufError::InvalidJson(format!("snapshot.json: {e}")))?;
    check_role_and_expiry(
        "snapshot",
        &snapshot.role_type,
        &snapshot.expires,
        now_rfc3339,
    )?;
    check_no_rollback("snapshot", trusted.snapshot_version, snapshot.version)?;
    if snapshot.version != snap_ref.version {
        return Err(TufError::VersionMismatch {
            role: "snapshot",
            expected_version: snap_ref.version,
            actual_version: snapshot.version,
        });
    }

    let targets_ref = snapshot
        .meta
        .get(TUF_TARGETS_META_KEY)
        .ok_or(TufError::MissingMetadataReference {
            parent: "snapshot",
            child: TUF_TARGETS_META_KEY,
        })?;
    verify_bytes_meta(
        TUF_TARGETS_META_KEY,
        targets_raw,
        targets_ref.length,
        &targets_ref.hashes,
        true,
    )?;

    let targets: TufTargets = serde_json::from_slice(targets_raw)
        .map_err(|e| TufError::InvalidJson(format!("targets.json: {e}")))?;
    check_role_and_expiry(
        "targets",
        &targets.role_type,
        &targets.expires,
        now_rfc3339,
    )?;
    check_no_rollback("targets", trusted.targets_version, targets.version)?;
    if targets.version != targets_ref.version {
        return Err(TufError::VersionMismatch {
            role: "targets",
            expected_version: targets_ref.version,
            actual_version: targets.version,
        });
    }

    let next_state = TufTrustedState {
        root_version: root.version,
        timestamp_version: timestamp.version,
        snapshot_version: snapshot.version,
        targets_version: targets.version,
    };
    Ok((targets, next_state))
}

/// Verify a target artifact's byte length and SHA-256 digest against verified `TufTargets`.
pub fn verify_target_bytes(
    targets: &TufTargets,
    target_path: &str,
    artifact_bytes: &[u8],
) -> Result<String, TufError> {
    let desc = targets
        .targets
        .get(target_path)
        .ok_or_else(|| TufError::TargetNotFound(target_path.to_string()))?;

    let digest = verify_bytes_meta(
        target_path,
        artifact_bytes,
        Some(desc.length),
        &desc.hashes,
        true,
    )?;
    digest.ok_or_else(|| TufError::MissingSha256(target_path.to_string()))
}

/// End-to-end verification of a TUF metadata chain and a downloaded `.admpkg` target artifact.
pub fn verify_tuf_target_artifact(
    root: &TufRoot,
    timestamp_raw: &[u8],
    snapshot_raw: &[u8],
    targets_raw: &[u8],
    trusted: &TufTrustedState,
    now_rfc3339: &str,
    target_path: &str,
    artifact_bytes: &[u8],
) -> Result<TufVerifiedTarget, TufError> {
    let (targets, updated_state) = verify_tuf_chain(
        root,
        timestamp_raw,
        snapshot_raw,
        targets_raw,
        trusted,
        now_rfc3339,
    )?;
    let sha256 = verify_target_bytes(&targets, target_path, artifact_bytes)?;
    Ok(TufVerifiedTarget {
        target_path: target_path.to_string(),
        length: artifact_bytes.len() as u64,
        sha256,
        updated_state,
    })
}
