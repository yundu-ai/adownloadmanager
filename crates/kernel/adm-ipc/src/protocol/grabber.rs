use serde::{Deserialize, Serialize};
use std::fmt;

use crate::protocol::dto::{default_queue_id, QueueScheduleDto};
use crate::settings::REDACTED_SECRET;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrabberDomainScope {
    #[default]
    SameHost,
    IncludeSubdomains,
    AllowExternalResources,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrabberLayoutMode {
    #[default]
    MirrorDirectory,
    FlatDirectory,
    ByCategory,
}

fn default_grabber_depth() -> u8 {
    2
}

fn default_grabber_concurrency() -> usize {
    4
}

fn default_use_site_logins() -> bool {
    true
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrabberProjectConfigDto {
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub start_url: String,
    #[serde(default = "default_grabber_depth")]
    pub max_depth: u8,
    #[serde(default)]
    pub external_max_depth: u8,
    #[serde(default)]
    pub forbid_parent_directory: bool,
    #[serde(default)]
    pub domain_scope: GrabberDomainScope,
    #[serde(default)]
    pub include_domain_patterns: Vec<String>,
    #[serde(default)]
    pub exclude_domain_patterns: Vec<String>,
    #[serde(default)]
    pub include_path_patterns: Vec<String>,
    #[serde(default)]
    pub exclude_path_patterns: Vec<String>,
    #[serde(default)]
    pub include_extensions: Vec<String>,
    #[serde(default)]
    pub exclude_extensions: Vec<String>,
    #[serde(default)]
    pub filename_patterns: Vec<String>,
    #[serde(default)]
    pub include_mime_prefixes: Vec<String>,
    #[serde(default)]
    pub min_size_bytes: Option<u64>,
    #[serde(default)]
    pub max_size_bytes: Option<u64>,
    #[serde(default)]
    pub hide_duplicate_files: bool,
    #[serde(default)]
    pub auto_download: bool,
    #[serde(default)]
    pub rewrite_links_for_offline: bool,
    #[serde(default)]
    pub cookie_header: Option<String>,
    #[serde(default = "default_use_site_logins")]
    pub use_site_logins: bool,
    #[serde(default = "default_grabber_concurrency")]
    pub max_concurrency: usize,
    #[serde(default)]
    pub polite_delay_ms: u64,
    #[serde(default)]
    pub target_dir: String,
    #[serde(default)]
    pub layout_mode: GrabberLayoutMode,
    #[serde(default = "default_queue_id")]
    pub queue_id: String,
    #[serde(default)]
    pub schedule: Option<QueueScheduleDto>,
}

impl Default for GrabberProjectConfigDto {
    fn default() -> Self {
        Self {
            project_id: String::new(),
            name: String::new(),
            start_url: String::new(),
            max_depth: default_grabber_depth(),
            external_max_depth: 0,
            forbid_parent_directory: false,
            domain_scope: GrabberDomainScope::default(),
            include_domain_patterns: Vec::new(),
            exclude_domain_patterns: Vec::new(),
            include_path_patterns: Vec::new(),
            exclude_path_patterns: Vec::new(),
            include_extensions: Vec::new(),
            exclude_extensions: Vec::new(),
            filename_patterns: Vec::new(),
            include_mime_prefixes: Vec::new(),
            min_size_bytes: None,
            max_size_bytes: None,
            hide_duplicate_files: false,
            auto_download: false,
            rewrite_links_for_offline: false,
            cookie_header: None,
            use_site_logins: default_use_site_logins(),
            max_concurrency: default_grabber_concurrency(),
            polite_delay_ms: 0,
            target_dir: String::new(),
            layout_mode: GrabberLayoutMode::default(),
            queue_id: default_queue_id(),
            schedule: None,
        }
    }
}

impl fmt::Debug for GrabberProjectConfigDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cookie_display = match self.cookie_header.as_deref() {
            Some(c) if !c.is_empty() => "[REDACTED]",
            _ => "",
        };
        f.debug_struct("GrabberProjectConfigDto")
            .field("project_id", &self.project_id)
            .field("name", &self.name)
            .field("start_url", &self.start_url)
            .field("max_depth", &self.max_depth)
            .field("external_max_depth", &self.external_max_depth)
            .field("forbid_parent_directory", &self.forbid_parent_directory)
            .field("domain_scope", &self.domain_scope)
            .field("include_domain_patterns", &self.include_domain_patterns)
            .field("exclude_domain_patterns", &self.exclude_domain_patterns)
            .field("include_path_patterns", &self.include_path_patterns)
            .field("exclude_path_patterns", &self.exclude_path_patterns)
            .field("include_extensions", &self.include_extensions)
            .field("exclude_extensions", &self.exclude_extensions)
            .field("filename_patterns", &self.filename_patterns)
            .field("include_mime_prefixes", &self.include_mime_prefixes)
            .field("min_size_bytes", &self.min_size_bytes)
            .field("max_size_bytes", &self.max_size_bytes)
            .field("hide_duplicate_files", &self.hide_duplicate_files)
            .field("auto_download", &self.auto_download)
            .field("rewrite_links_for_offline", &self.rewrite_links_for_offline)
            .field("cookie_header", &cookie_display)
            .field("use_site_logins", &self.use_site_logins)
            .field("max_concurrency", &self.max_concurrency)
            .field("polite_delay_ms", &self.polite_delay_ms)
            .field("target_dir", &self.target_dir)
            .field("layout_mode", &self.layout_mode)
            .field("queue_id", &self.queue_id)
            .field("schedule", &self.schedule)
            .finish()
    }
}

impl GrabberProjectConfigDto {
    /// Return a redacted copy suitable for IPC responses/broadcasts (ADR-0005).
    pub fn redacted(&self) -> Self {
        let mut copy = self.clone();
        if let Some(c) = copy.cookie_header.as_deref() {
            if !c.is_empty() {
                copy.cookie_header = Some(REDACTED_SECRET.to_string());
            }
        }
        copy
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrabberResourceDto {
    pub url: String,
    pub relative_path: String,
    pub filename: String,
    pub resource_kind: String,
    #[serde(default)]
    pub mime: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    pub depth: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrabberProjectStatusDto {
    pub config: GrabberProjectConfigDto,
    pub state: String,
    pub pages_crawled: usize,
    #[serde(default)]
    pub resources: Vec<GrabberResourceDto>,
}

impl GrabberProjectStatusDto {
    /// Return a redacted copy suitable for IPC responses/broadcasts (ADR-0005).
    pub fn redacted(&self) -> Self {
        Self {
            config: self.config.redacted(),
            state: self.state.clone(),
            pages_crawled: self.pages_crawled,
            resources: self.resources.clone(),
        }
    }
}

/// Persisted built-in or user-created Grabber Project preset template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrabberTemplateDto {
    pub template_id: String,
    pub name: String,
    #[serde(default)]
    pub is_builtin: bool,
    pub config_json: String,
    #[serde(default)]
    pub updated_at: i64,
}
