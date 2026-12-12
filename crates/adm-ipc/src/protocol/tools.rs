use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalToolKindDto {
    Biliup,
    DouyinOpenCli,
    YtDlp,
    BilibiliCli,
}

impl ExternalToolKindDto {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Biliup => "biliup",
            Self::DouyinOpenCli => "douyin_open_cli",
            Self::YtDlp => "yt_dlp",
            Self::BilibiliCli => "bilibili_cli",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Biliup => "biliup (B站投稿 CLI)",
            Self::DouyinOpenCli => "douyin-open-cli (抖音开放 CLI)",
            Self::YtDlp => "yt-dlp (全平台字幕/媒体兜底)",
            Self::BilibiliCli => "bilibili-cli (B站动态与字幕辅助)",
        }
    }

    pub fn supports_managed_install(self) -> bool {
        !matches!(self, Self::BilibiliCli)
    }

    pub fn all() -> [Self; 4] {
        [
            Self::Biliup,
            Self::DouyinOpenCli,
            Self::YtDlp,
            Self::BilibiliCli,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolPathSourceDto {
    Custom,
    Managed,
    SystemPath,
    #[default]
    NotFound,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExternalToolStatusDto {
    pub tool: ExternalToolKindDto,
    pub display_name: String,
    pub installed: bool,
    pub managed_install_supported: bool,
    pub source: ToolPathSourceDto,
    #[serde(default)]
    pub resolved_path: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    pub platform_supported: bool,
    #[serde(default)]
    pub platform_note: Option<String>,
    #[serde(default)]
    pub install_hint: Option<String>,
    #[serde(default)]
    pub python_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallExternalToolRequest {
    pub tool: ExternalToolKindDto,
    #[serde(default)]
    pub download_url_override: Option<String>,
    #[serde(default)]
    pub expected_sha256_override: Option<String>,
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExternalToolProgressEvent {
    pub tool: ExternalToolKindDto,
    /// `"downloading"` | `"verifying"` | `"installing"` | `"completed"` | `"failed"`
    pub stage: String,
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SetExternalToolPathRequest {
    pub tool: ExternalToolKindDto,
    pub custom_path: String,
}

/// Persistent user configuration for managed and custom external CLI tools.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ExternalToolsSettings {
    pub custom_paths: HashMap<String, String>,
    pub managed_root_override: String,
}
