pub mod capture;
pub mod extensions;
pub mod hooks;

use serde::{Deserialize, Serialize};

pub use capture::{
    ActiveMediaScopeDto, CaptureEnrichRequestDto, CaptureEnrichResponseDto, CaptureFieldScope,
    CaptureFieldSourceDto, CaptureFieldSourceKind, CaptureMediaCandidateDto, CaptureRuleDto,
    CaptureSubtitleCandidateDto,
};
pub use extensions::{
    PluginSubtitleFetchRequestDto, PluginSubtitleFetchResponseDto, PluginSubtitleTrackPayloadDto,
    PluginTransferCanHandleRequestDto, PluginTransferCanHandleResponseDto,
    PluginTransferExecuteRequestDto, PluginTransferExecuteResponseDto, PluginTransferProgressDto,
    PluginTrustTier,
};
pub use hooks::{
    PluginAfterDownloadRequestDto, PluginAfterDownloadResponseDto, PluginBeforeDownloadRequestDto,
    PluginBeforeDownloadResponseDto, PluginResolveUrlRequestDto, PluginResolveUrlResponseDto,
    PluginResolveUrlResultDto,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginRuntimeKind {
    Declarative,
    Js,
    Ts,
    Wasm,
    Sidecar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginSourceKind {
    Builtin,
    User,
    UserOverride,
    DevLinked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginStatus {
    Active,
    Disabled,
    PendingApproval,
    Invalid,
    Resolved,
    Starting,
    Stopping,
    Faulted,
    DependencyError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginCapability {
    Capture,
    ResolveUrl,
    DownloadHooks,
    TransferExecutor,
    SubtitleProvider,
    Publish,
    Ui,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginNetworkPermissionDto {
    #[serde(default)]
    pub domains: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginFsPermissionDto {
    #[serde(default)]
    pub plugin_data: bool,
    #[serde(default)]
    pub download_artifacts: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginProcessPermissionDto {
    #[serde(default)]
    pub programs: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPublishPermissionDto {
    #[serde(default)]
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPermissionsDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<PluginNetworkPermissionDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fs: Option<PluginFsPermissionDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<PluginProcessPermissionDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish: Option<PluginPublishPermissionDto>,
}

impl PluginPermissionsDto {
    /// Returns true if any sensitive capability permission is declared.
    pub fn has_sensitive_permissions(&self) -> bool {
        self.network.as_ref().is_some_and(|n| !n.domains.is_empty())
            || self
                .fs
                .as_ref()
                .is_some_and(|f| f.plugin_data || f.download_artifacts)
            || self
                .process
                .as_ref()
                .is_some_and(|p| !p.programs.is_empty())
            || self
                .publish
                .as_ref()
                .is_some_and(|p| !p.platforms.is_empty())
    }

    /// Canonical normalized representation for stable hashing and permission diff checks.
    pub fn normalized(&self) -> Self {
        let network = self.network.as_ref().and_then(|n| {
            let mut domains: Vec<String> = n
                .domains
                .iter()
                .map(|d| d.trim().to_ascii_lowercase())
                .filter(|d| !d.is_empty())
                .collect();
            domains.sort();
            domains.dedup();
            (!domains.is_empty()).then_some(PluginNetworkPermissionDto { domains })
        });
        let fs = self.fs.as_ref().and_then(|f| {
            (f.plugin_data || f.download_artifacts).then_some(PluginFsPermissionDto {
                plugin_data: f.plugin_data,
                download_artifacts: f.download_artifacts,
            })
        });
        let process = self.process.as_ref().and_then(|p| {
            let mut programs: Vec<String> = p
                .programs
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            programs.sort();
            programs.dedup();
            (!programs.is_empty()).then_some(PluginProcessPermissionDto { programs })
        });
        let publish = self.publish.as_ref().and_then(|p| {
            let mut platforms: Vec<String> = p
                .platforms
                .iter()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            platforms.sort();
            platforms.dedup();
            (!platforms.is_empty()).then_some(PluginPublishPermissionDto { platforms })
        });
        Self {
            network,
            fs,
            process,
            publish,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSummaryDto {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    pub runtime: PluginRuntimeKind,
    pub source: PluginSourceKind,
    pub status: PluginStatus,
    pub enabled: bool,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub host_patterns: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<PluginCapability>,
    #[serde(default)]
    pub permissions: PluginPermissionsDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_permissions: Option<PluginPermissionsDto>,
    #[serde(default)]
    pub needs_permission_approval: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_schema: Option<serde_json::Value>,
    #[serde(default)]
    pub settings: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_diagnostic: Option<String>,
    #[serde(default)]
    pub has_capture_rule: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wit_version: Option<String>,
    #[serde(default)]
    pub trust_tier: PluginTrustTier,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginsListPayload {
    pub version: u64,
    pub plugins: Vec<PluginSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetPluginEnabledRequest {
    pub plugin_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovePluginPermissionsRequest {
    pub plugin_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevokePluginPermissionsRequest {
    pub plugin_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdatePluginSettingsRequest {
    pub plugin_id: String,
    pub settings: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPluginRequest {
    pub source_path: String,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginActionResultDto {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub validation_errors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginSummaryDto>,
}
