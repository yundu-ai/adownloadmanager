use adm_ipc::{
    ActiveMediaScopeDto, CaptureFieldSourceDto, CaptureRuleDto, PluginCapability,
    PluginPermissionsDto, PluginRuntimeKind, SubtitleProtocolKind,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestCaptureSection {
    #[serde(default)]
    pub host_patterns: Vec<String>,
    #[serde(default)]
    pub title_selector: Option<String>,
    #[serde(default)]
    pub active_media_scope: Option<ActiveMediaScopeDto>,
    #[serde(default)]
    pub fields: BTreeMap<String, Vec<CaptureFieldSourceDto>>,
    #[serde(default)]
    pub response_url_patterns: Vec<String>,
    #[serde(default)]
    pub media_json_paths: Vec<String>,
    #[serde(default)]
    pub media_regexes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub browser_actions: Vec<serde_json::Value>,
    #[serde(default)]
    pub subtitle_url_patterns: Vec<String>,
    #[serde(default)]
    pub subtitle_json_paths: Vec<String>,
    #[serde(default)]
    pub subtitle_regexes: Vec<String>,
    #[serde(default)]
    pub subtitle_protocol: SubtitleProtocolKind,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestEnginesSection {
    #[serde(default)]
    pub adm: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestSidecarSection {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env_allowlist: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub homepage: Option<String>,
    pub runtime: PluginRuntimeKind,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub host_patterns: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<PluginCapability>,
    #[serde(default)]
    pub permissions: PluginPermissionsDto,
    #[serde(default)]
    pub capture: Option<ManifestCaptureSection>,
    #[serde(default)]
    pub settings_schema: Option<Value>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub engines: Option<ManifestEnginesSection>,
    #[serde(default)]
    pub wit_version: Option<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
    #[serde(default)]
    pub optional_dependencies: BTreeMap<String, String>,
    #[serde(default)]
    pub requires_tools: Vec<String>,
    #[serde(default)]
    pub sidecar: Option<ManifestSidecarSection>,
    #[serde(default)]
    pub integrity: Option<String>,
}

impl PluginManifest {
    pub fn effective_host_patterns(&self) -> Vec<String> {
        if !self.host_patterns.is_empty() {
            return self.host_patterns.clone();
        }
        self.capture
            .as_ref()
            .map(|c| c.host_patterns.clone())
            .unwrap_or_default()
    }

    pub fn has_capability(&self, cap: PluginCapability) -> bool {
        self.capabilities.contains(&cap)
    }

    pub fn to_capture_rule(&self, enabled: bool) -> Option<CaptureRuleDto> {
        let capture = self.capture.as_ref()?;
        let host_patterns = if capture.host_patterns.is_empty() {
            self.host_patterns.clone()
        } else {
            capture.host_patterns.clone()
        };
        if host_patterns.is_empty() {
            return None;
        }
        let supports_enrich_hook = self.runtime != PluginRuntimeKind::Declarative
            && self.has_capability(PluginCapability::Capture);
        Some(CaptureRuleDto {
            id: self.id.clone(),
            plugin_id: self.id.clone(),
            name: self.name.clone(),
            enabled,
            priority: self.priority,
            host_patterns,
            title_selector: capture.title_selector.clone(),
            active_media_scope: capture.active_media_scope.clone(),
            fields: capture.fields.clone(),
            response_url_patterns: capture.response_url_patterns.clone(),
            media_json_paths: capture.media_json_paths.clone(),
            media_regexes: capture.media_regexes.clone(),
            browser_actions: capture.browser_actions.clone(),
            subtitle_url_patterns: capture.subtitle_url_patterns.clone(),
            subtitle_json_paths: capture.subtitle_json_paths.clone(),
            subtitle_regexes: capture.subtitle_regexes.clone(),
            subtitle_protocol: capture.subtitle_protocol,
            supports_enrich_hook,
        })
    }
}

/// Deterministic SHA-256 fingerprint of a normalized permission set.
pub fn permissions_hash(perms: &PluginPermissionsDto) -> String {
    let normalized = perms.normalized();
    let canonical = serde_json::to_vec(&normalized).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(canonical);
    hex::encode(hasher.finalize())
}

/// Strict domain pattern matching: exact match, `*.example.com`, or `*`.
pub fn matches_host_pattern(host: &str, pattern: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    let p = pattern.trim().to_ascii_lowercase();
    if h.is_empty() || p.is_empty() {
        return false;
    }
    if p == "*" {
        return true;
    }
    if let Some(suffix) = p.strip_prefix("*.") {
        if suffix.is_empty() {
            return false;
        }
        return h == suffix || h.ends_with(&format!(".{suffix}"));
    }
    h == p
}

/// Returns specificity tier for deterministic pipeline ranking:
/// 3 = exact domain, 2 = wildcard subdomain (`*.example.com`), 1 = global (`*`), 0 = no match.
pub fn host_pattern_specificity(host: &str, patterns: &[String]) -> u8 {
    let mut best = 0u8;
    for pat in patterns {
        if !matches_host_pattern(host, pat) {
            continue;
        }
        let trimmed = pat.trim();
        let tier = if trimmed == "*" {
            1
        } else if trimmed.starts_with("*.") {
            2
        } else {
            3
        };
        if tier > best {
            best = tier;
        }
    }
    best
}

pub fn is_valid_plugin_id(id: &str) -> bool {
    if id.len() < 3 || id.len() > 128 || !id.contains('.') {
        return false;
    }
    let parts: Vec<&str> = id.split('.').collect();
    if parts.len() < 2 {
        return false;
    }
    for (idx, part) in parts.iter().enumerate() {
        if part.is_empty() {
            return false;
        }
        let bytes = part.as_bytes();
        let first_ok = if idx == 0 {
            bytes[0].is_ascii_lowercase()
        } else {
            bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()
        };
        if !first_ok {
            return false;
        }
        if !bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_host_pattern_rejects_empty_wildcard_suffix() {
        assert!(!matches_host_pattern("evil.com.", "*."));
        assert!(!matches_host_pattern(".", "*."));
        assert!(!matches_host_pattern("example.com", "*."));
        assert!(matches_host_pattern("sub.example.com", "*.example.com"));
        assert!(matches_host_pattern("example.com", "*.example.com"));
        assert!(!matches_host_pattern("notexample.com", "*.example.com"));
        assert!(matches_host_pattern("anything.example", "*"));
    }
}
