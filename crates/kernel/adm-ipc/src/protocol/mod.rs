pub mod dto;
pub mod grabber;
pub mod media;
pub mod messages;
pub mod plugin;
pub mod publish;
pub mod publish_task;
pub mod subtitle;
pub mod tools;

use serde::{Deserialize, Serialize};

pub use dto::{
    default_max_retries, default_queue_id, default_retry_interval_secs, default_sync_interval_mins,
    filter_non_sensitive_headers, is_sensitive_header_name, AntivirusPresetDto, BatchDownloadItem,
    CategoryRule, DownloadOfferDto, DuplicateUrlAction, HealthDiagnosticsDto, MediaProbeResultDto,
    MediaSelectionDto, MediaVariantDto, NativeHostStatusDto, OfferAction, OfferDownloadRequest,
    QueueCompletionAction,
    QueueDto, QueueScheduleDto, QueueType, RemuxBackendPreference, SegmentDto, SiteRule,
    TaskCompletionAction, TaskStatusDto, TaskTraceEventDto, TaskTracePayload, ZipEntryInfoDto, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, DEFAULT_MAX_RETRIES,
    DEFAULT_RETRY_INTERVAL_SECS, DEFAULT_SYNC_INTERVAL_MINS, MAIN_QUEUE_ID,
};
pub use grabber::{
    GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto, GrabberProjectStatusDto,
    GrabberResourceDto, GrabberTemplateDto,
};
pub use messages::MessageBody;
pub use plugin::{
    ActiveMediaScopeDto, ApprovePluginPermissionsRequest, CaptureEnrichRequestDto,
    CaptureEnrichResponseDto, CaptureFieldScope, CaptureFieldSourceDto, CaptureFieldSourceKind,
    CaptureMediaCandidateDto, CaptureRuleDto, CaptureSubtitleCandidateDto, ImportPluginRequest,
    PluginActionResultDto, PluginAfterDownloadRequestDto, PluginAfterDownloadResponseDto,
    PluginBeforeDownloadRequestDto, PluginBeforeDownloadResponseDto, PluginCapability,
    PluginFsPermissionDto, PluginNetworkPermissionDto, PluginPermissionsDto,
    PluginProcessPermissionDto, PluginPublishPermissionDto, PluginResolveUrlRequestDto,
    PluginResolveUrlResponseDto, PluginResolveUrlResultDto, PluginRuntimeKind, PluginSourceKind,
    PluginStatus, PluginSubtitleFetchRequestDto, PluginSubtitleFetchResponseDto,
    PluginSubtitleTrackPayloadDto, PluginSummaryDto, PluginTransferCanHandleRequestDto,
    PluginTransferCanHandleResponseDto, PluginTransferExecuteRequestDto,
    PluginTransferExecuteResponseDto, PluginTransferProgressDto, PluginTrustTier,
    PluginsListPayload, RevokePluginPermissionsRequest, SetPluginEnabledRequest,
    UpdatePluginSettingsRequest,
};
pub use publish::{
    AuthStatus, CreatePublishAccountRequest, DouyinVideoListResult, ListDouyinVideosRequest,
    LogoutPublishAccountRequest, PublishAccountAuthEvent, PublishAccountDto, PublishAdapterKind,
    PublishPlatform, RefreshPublishAccountRequest, StartPublishAccountLoginRequest,
    UpdatePublishAccountRequest,
};
pub use publish_task::{
    BilibiliPublishMetadata, CompleteManualPublishRequest, DouyinPublishMetadata,
    PublishContentKind, PublishDraftPromptEvent, PublishTaskDto, PublishTaskMetadata,
    PublishTaskStatus, PublishTaskTargetDraft, SubmitPublishDraftRequest,
};
pub use subtitle::{
    default_preferred_translate_languages, has_sidecar_subtitles, DownSubSessionDto,
    DownloadSubtitlesRequest,
    DownloadSubtitlesResult, DownloadVideoWithSubtitlesRequest, FetchSubtitlesFromUrlRequest,
    OpenDownSubRequest, SubtitleAttachmentsConfigDto, SubtitleDeliveryMode,
    SubtitleOutputFormatDto, SubtitlePreferences, SubtitleProtocolKind, SubtitleSourceKind,
    SubtitleTrackDto, SubtitlesDetectedPayload,
};
pub use tools::{
    ExternalToolKindDto, ExternalToolProgressEvent, ExternalToolStatusDto, ExternalToolsSettings,
    InstallExternalToolRequest, SetExternalToolPathRequest, ToolPathSourceDto,
};

pub const PROTOCOL_VERSION: u32 = 1;
pub const DEFAULT_WS_PORT: u16 = 17890;
pub const NATIVE_HOST_NAME: &str = adm_platform::setup::NATIVE_HOST_NAME;
pub const WINDOWS_PIPE_NAME: &str = adm_platform::paths::WINDOWS_PIPE_NAME;

/// Canonical message envelope shared across BOTH channels:
/// 1. Primary low-latency channel: Local WebSocket (`ws://127.0.0.1:17890`)
/// 2. Fallback / auto-launch channel: Chrome/Firefox Native Messaging (`stdio`) -> Local Socket -> `adm-daemon`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    /// Monotonic sequence number used for async request/response correlation.
    pub seq: u64,
    /// Optional reply-to sequence number when this envelope answers a request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<u64>,
    #[serde(flatten)]
    pub body: MessageBody,
}

impl Envelope {
    pub fn request(seq: u64, body: MessageBody) -> Self {
        Self {
            seq,
            reply_to: None,
            body,
        }
    }

    pub fn reply(seq: u64, reply_to: u64, body: MessageBody) -> Self {
        Self {
            seq,
            reply_to: Some(reply_to),
            body,
        }
    }
}

/// Returns true if a task status string represents an actively running download, probe, recording, or remux stage.
pub fn is_active_task_status(status: &str) -> bool {
    status.starts_with("downloading")
        || status.starts_with("probing")
        || status.starts_with("recording")
        || status == "active"
        || status == "remuxing"
        || status == "fetching manifest"
}
