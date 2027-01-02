#[cfg(test)]
mod tests;

use crate::{PluginError, Result};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Default per-plugin KV storage quota: 64 MiB.
pub const DEFAULT_KV_QUOTA_BYTES: usize = 64 * 1024 * 1024;

/// Placeholder used when redacting secret settings for UI/log display.
pub const REDACTED_PLACEHOLDER: &str = "***REDACTED***";

/// Custom Draft 2020-12 JSON Schema annotation marking a secret property.
pub const SECRET_SCHEMA_MARKER: &str = "x-adm-secret";

static TMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Isolated, quota-enforced, atomically persisted JSON KV store located at:
/// `<data_root>/plugin_data/<plugin_id>/kv.json`.
#[derive(Debug, Clone)]
pub struct PluginKvStore {
    plugin_id: String,
    file_path: PathBuf,
    quota_bytes: usize,
}

impl PluginKvStore {
    pub fn new(data_root: impl AsRef<Path>, plugin_id: impl AsRef<str>) -> Result<Self> {
        Self::with_quota(data_root, plugin_id, DEFAULT_KV_QUOTA_BYTES)
    }

    pub fn with_quota(
        data_root: impl AsRef<Path>,
        plugin_id: impl AsRef<str>,
        quota_bytes: usize,
    ) -> Result<Self> {
        let id = plugin_id.as_ref().trim();
        validate_safe_plugin_id_segment(id)?;

        let file_path = data_root
            .as_ref()
            .join("plugin_data")
            .join(id)
            .join("kv.json");

        Ok(Self {
            plugin_id: id.to_string(),
            file_path,
            quota_bytes,
        })
    }

    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    pub fn quota_bytes(&self) -> usize {
        self.quota_bytes
    }

    pub fn get(&self, key: &str) -> Result<Option<Value>> {
        validate_kv_key(key)?;
        let map = self.load_map()?;
        Ok(map.get(key).cloned())
    }

    pub fn set(&self, key: &str, value: Value) -> Result<()> {
        validate_kv_key(key)?;
        let mut map = self.load_map()?;
        map.insert(key.to_string(), value);
        self.save_map(&map)
    }

    pub fn delete(&self, key: &str) -> Result<bool> {
        validate_kv_key(key)?;
        let mut map = self.load_map()?;
        let removed = map.remove(key).is_some();
        if removed {
            self.save_map(&map)?;
        }
        Ok(removed)
    }

    pub fn list_keys(&self) -> Result<Vec<String>> {
        let map = self.load_map()?;
        Ok(map.into_keys().collect())
    }

    pub fn clear(&self) -> Result<()> {
        if !self.file_path.exists() {
            return Ok(());
        }
        self.save_map(&BTreeMap::new())
    }

    pub fn size_bytes(&self) -> Result<usize> {
        if !self.file_path.exists() {
            return Ok(0);
        }
        let meta = std::fs::metadata(&self.file_path)?;
        Ok(usize::try_from(meta.len()).unwrap_or(usize::MAX))
    }

    fn load_map(&self) -> Result<BTreeMap<String, Value>> {
        if !self.file_path.exists() {
            return Ok(BTreeMap::new());
        }
        reject_symlink(&self.file_path)?;
        let bytes = std::fs::read(&self.file_path)?;
        if bytes.is_empty() {
            return Ok(BTreeMap::new());
        }
        let map: BTreeMap<String, Value> = serde_json::from_slice(&bytes)?;
        Ok(map)
    }

    fn save_map(&self, map: &BTreeMap<String, Value>) -> Result<()> {
        let serialized = serde_json::to_vec_pretty(map)?;
        if serialized.len() > self.quota_bytes {
            return Err(PluginError::Runtime(format!(
                "KV store quota exceeded for plugin '{}': {} bytes > {} bytes limit",
                self.plugin_id,
                serialized.len(),
                self.quota_bytes
            )));
        }

        reject_symlink(&self.file_path)?;
        let parent = self.file_path.parent().ok_or_else(|| {
            PluginError::InvalidPackage("KV store path has no parent directory".to_string())
        })?;
        std::fs::create_dir_all(parent)?;

        let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_name = format!("kv.json.{}.{seq}.tmp", std::process::id());
        let tmp_path = parent.join(tmp_name);

        let write_result = (|| -> std::io::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)?;
            file.write_all(&serialized)?;
            file.sync_all()?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err.into());
        }

        if let Err(err) = std::fs::rename(&tmp_path, &self.file_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err.into());
        }

        Ok(())
    }
}

fn validate_safe_plugin_id_segment(id: &str) -> Result<()> {
    if id.is_empty()
        || id.contains("..")
        || id.contains('/')
        || id.contains('\\')
        || id.contains('\0')
    {
        return Err(PluginError::PermissionDenied(format!(
            "invalid plugin id '{id}' for isolated KV store"
        )));
    }
    let mut comps = Path::new(id).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(PluginError::PermissionDenied(format!(
            "plugin id '{id}' must be a single safe path segment"
        ))),
    }
}

fn validate_kv_key(key: &str) -> Result<()> {
    if key.is_empty() {
        return Err(PluginError::Validation(vec![
            "KV store key must not be empty".to_string(),
        ]));
    }
    Ok(())
}

fn reject_symlink(path: &Path) -> Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(PluginError::PermissionDenied(format!(
                "refusing to access symlinked KV store path '{}'",
                path.display()
            )));
        }
    }
    Ok(())
}

/// Guards sensitive plugin settings annotated with `"x-adm-secret": true`
/// in Draft 2020-12 `settings_schema`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SecretSettingsGuard;

impl SecretSettingsGuard {
    /// Recursively collect all property paths marked with `"x-adm-secret": true`.
    pub fn collect_secret_paths(schema: &Value) -> Vec<Vec<String>> {
        let mut paths = Vec::new();
        let mut prefix = Vec::new();
        collect_paths_recursive(schema, &mut prefix, &mut paths);
        paths.sort();
        paths.dedup();
        paths
    }

    /// Replace all present non-null secret values with `"***REDACTED***"` for UI/log display.
    pub fn redact_secrets(schema: &Value, value: &Value) -> Value {
        let paths = Self::collect_secret_paths(schema);
        let mut cloned = value.clone();
        for path in &paths {
            redact_at_path(&mut cloned, path);
        }
        cloned
    }

    /// Split a settings JSON object into `(public_settings, secrets_map)`.
    ///
    /// Keys in `secrets_map` are dot-joined property paths (e.g. `"auth.api_key"`).
    pub fn split_secrets(schema: &Value, value: &Value) -> (Value, BTreeMap<String, Value>) {
        let paths = Self::collect_secret_paths(schema);
        let mut public_settings = value.clone();
        let mut secrets_map = BTreeMap::new();

        for path in &paths {
            if let Some(secret_val) = remove_at_path(&mut public_settings, path) {
                if !secret_val.is_null() {
                    secrets_map.insert(path.join("."), secret_val);
                }
            }
        }

        (public_settings, secrets_map)
    }

    /// Merge previously split `secrets_map` back into `public_settings`.
    pub fn merge_secrets(public_settings: &Value, secrets_map: &BTreeMap<String, Value>) -> Value {
        let mut merged = if public_settings.is_object() {
            public_settings.clone()
        } else {
            Value::Object(Map::new())
        };

        for (dotted_key, secret_val) in secrets_map {
            let path: Vec<String> = dotted_key
                .split('.')
                .filter(|seg| !seg.is_empty())
                .map(str::to_string)
                .collect();
            if !path.is_empty() {
                insert_at_path(&mut merged, &path, secret_val.clone());
            }
        }

        merged
    }
}

fn collect_paths_recursive(schema: &Value, prefix: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    let Some(obj) = schema.as_object() else {
        return;
    };

    if let Some(Value::Object(props)) = obj.get("properties") {
        for (prop_name, prop_schema) in props {
            prefix.push(prop_name.clone());
            let is_secret = prop_schema
                .get(SECRET_SCHEMA_MARKER)
                .and_then(Value::as_bool)
                == Some(true);
            if is_secret {
                out.push(prefix.clone());
            } else {
                collect_paths_recursive(prop_schema, prefix, out);
            }
            prefix.pop();
        }
    }

    for combiner in ["allOf", "anyOf", "oneOf"] {
        if let Some(Value::Array(subschemas)) = obj.get(combiner) {
            for sub in subschemas {
                collect_paths_recursive(sub, prefix, out);
            }
        }
    }
}

fn redact_at_path(root: &mut Value, path: &[String]) {
    if path.is_empty() {
        return;
    }
    let mut current = root;
    for seg in &path[..path.len() - 1] {
        let Some(map) = current.as_object_mut() else {
            return;
        };
        let Some(next) = map.get_mut(seg) else {
            return;
        };
        current = next;
    }
    if let Some(map) = current.as_object_mut() {
        let leaf = &path[path.len() - 1];
        if let Some(slot) = map.get_mut(leaf) {
            if !slot.is_null() {
                *slot = Value::String(REDACTED_PLACEHOLDER.to_string());
            }
        }
    }
}

fn remove_at_path(root: &mut Value, path: &[String]) -> Option<Value> {
    if path.is_empty() {
        return None;
    }
    let mut current = root;
    for seg in &path[..path.len() - 1] {
        current = current.as_object_mut()?.get_mut(seg)?;
    }
    current.as_object_mut()?.remove(&path[path.len() - 1])
}

fn insert_at_path(root: &mut Value, path: &[String], value: Value) {
    if path.is_empty() {
        return;
    }
    let mut current = root;
    for seg in &path[..path.len() - 1] {
        if !current.is_object() {
            *current = Value::Object(Map::new());
        }
        let map = current.as_object_mut().expect("object ensured above");
        current = map
            .entry(seg.clone())
            .or_insert_with(|| Value::Object(Map::new()));
    }
    if !current.is_object() {
        *current = Value::Object(Map::new());
    }
    if let Some(map) = current.as_object_mut() {
        map.insert(path[path.len() - 1].clone(), value);
    }
}
