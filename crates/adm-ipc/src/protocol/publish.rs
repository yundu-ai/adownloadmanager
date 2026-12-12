use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishPlatform {
    Bilibili,
    Douyin,
}

impl PublishPlatform {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bilibili => "bilibili",
            Self::Douyin => "douyin",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bilibili" => Some(Self::Bilibili),
            "douyin" => Some(Self::Douyin),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishAdapterKind {
    Biliup,
    BilibiliCli,
    DouyinOpenCli,
    DouyinManualHandoff,
}

impl PublishAdapterKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Biliup => "biliup",
            Self::BilibiliCli => "bilibili_cli",
            Self::DouyinOpenCli => "douyin_open_cli",
            Self::DouyinManualHandoff => "douyin_manual_handoff",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "biliup" => Some(Self::Biliup),
            "bilibili_cli" | "bilibili_cli_dynamic" => Some(Self::BilibiliCli),
            "douyin_open_cli" => Some(Self::DouyinOpenCli),
            "douyin_manual_handoff" => Some(Self::DouyinManualHandoff),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthStatus {
    #[default]
    Unauthenticated,
    PendingQr,
    Authenticated,
    Expired,
    Unsupported,
}

impl AuthStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unauthenticated => "unauthenticated",
            Self::PendingQr => "pending_qr",
            Self::Authenticated => "authenticated",
            Self::Expired => "expired",
            Self::Unsupported => "unsupported",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pending_qr" => Self::PendingQr,
            "authenticated" => Self::Authenticated,
            "expired" => Self::Expired,
            "unsupported" => Self::Unsupported,
            _ => Self::Unauthenticated,
        }
    }
}

/// Non-sensitive metadata for an isolated multi-account creator Publish Account (ADR-0009).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishAccountDto {
    pub id: String,
    pub platform: PublishPlatform,
    pub alias: String,
    pub is_default: bool,
    pub credential_dir_key: String,
    #[serde(default)]
    pub biliup_auth_status: AuthStatus,
    #[serde(default)]
    pub bili_cli_auth_status: AuthStatus,
    #[serde(default)]
    pub douyin_cli_auth_status: AuthStatus,
    #[serde(default)]
    pub remote_uid: Option<String>,
    #[serde(default)]
    pub remote_nickname: Option<String>,
    #[serde(default)]
    pub remote_avatar_url: Option<String>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub last_checked_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreatePublishAccountRequest {
    pub platform: PublishPlatform,
    pub alias: String,
    #[serde(default)]
    pub set_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdatePublishAccountRequest {
    pub account_id: String,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StartPublishAccountLoginRequest {
    pub account_id: String,
    pub adapter: PublishAdapterKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RefreshPublishAccountRequest {
    pub account_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LogoutPublishAccountRequest {
    pub account_id: String,
    #[serde(default)]
    pub adapter: Option<PublishAdapterKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishAccountAuthEvent {
    pub session_id: String,
    pub account_id: String,
    pub adapter: PublishAdapterKind,
    /// `"qr_ready"` | `"polling"` | `"authenticated"` | `"timeout"` | `"cancelled"` | `"error"` | `"unsupported"`
    pub state: String,
    #[serde(default)]
    pub qr_image_path: Option<String>,
    #[serde(default)]
    pub qr_text: Option<String>,
    pub message: String,
    #[serde(default)]
    pub account: Option<PublishAccountDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListDouyinVideosRequest {
    pub account_id: String,
    #[serde(default)]
    pub count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DouyinVideoListResult {
    pub account_id: String,
    pub items: Vec<serde_json::Value>,
}
