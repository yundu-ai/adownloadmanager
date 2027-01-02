use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::protocol::media::SiteRule;
use crate::protocol::subtitle::SubtitleProtocolKind;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveMediaScopeDto {
    #[serde(default)]
    pub container_selectors: Vec<String>,
    #[serde(default)]
    pub modal_selectors: Vec<String>,
    #[serde(default = "default_true")]
    pub prefer_playing_video: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureFieldSourceKind {
    Dom,
    Global,
    ResponseJson,
    UrlParam,
    UrlRegex,
    Meta,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureFieldScope {
    #[default]
    ActiveMedia,
    Modal,
    Document,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureFieldSourceDto {
    pub kind: CaptureFieldSourceKind,
    #[serde(default)]
    pub scope: CaptureFieldScope,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selectors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub url_decode: bool,
    #[serde(default)]
    pub parse_json: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub url_patterns: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_key_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    #[serde(default)]
    pub group: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureRuleDto {
    pub id: String,
    pub plugin_id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub host_patterns: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_selector: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_media_scope: Option<ActiveMediaScopeDto>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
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
    #[serde(default)]
    pub supports_enrich_hook: bool,
}

impl CaptureRuleDto {
    /// Lift a legacy declarative `SiteRule` into the unified `CaptureRuleDto` format.
    pub fn from_legacy_site_rule(rule: &SiteRule) -> Self {
        Self {
            id: rule.id.clone(),
            plugin_id: format!("legacy.site_rule.{}", rule.id),
            name: rule.name.clone(),
            enabled: rule.enabled,
            priority: -500,
            host_patterns: rule.host_patterns.clone(),
            title_selector: rule.title_selector.clone(),
            active_media_scope: None,
            fields: BTreeMap::new(),
            response_url_patterns: rule.response_url_patterns.clone(),
            media_json_paths: rule.media_json_paths.clone(),
            media_regexes: rule.media_regexes.clone(),
            browser_actions: Vec::new(),
            subtitle_url_patterns: rule.subtitle_url_patterns.clone(),
            subtitle_json_paths: rule.subtitle_json_paths.clone(),
            subtitle_regexes: rule.subtitle_regexes.clone(),
            subtitle_protocol: rule.subtitle_protocol,
            supports_enrich_hook: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureMediaCandidateDto {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default)]
    pub drm_protected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureSubtitleCandidateDto {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CaptureEnrichRequestDto {
    pub page_url: String,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_title: Option<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, Option<String>>,
    #[serde(default)]
    pub raw_snapshots: serde_json::Value,
    #[serde(default)]
    pub media: Vec<CaptureMediaCandidateDto>,
    #[serde(default)]
    pub subtitles: Vec<CaptureSubtitleCandidateDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CaptureEnrichResponseDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subdirectory: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preferred_media_urls: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude_media_urls: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_media: Vec<CaptureMediaCandidateDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_subtitles: Vec<CaptureSubtitleCandidateDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub matched_plugin_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<String>,
}
