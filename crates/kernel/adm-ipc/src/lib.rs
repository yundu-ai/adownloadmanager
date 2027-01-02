pub mod auth;
pub mod batch_io;
pub mod framing;
pub mod protocol;
pub mod settings;

pub use auth::{
    is_authorized_ws_client, is_trusted_desktop_origin, is_trusted_extension_origin,
    load_or_create_token, token_file_path,
};
pub use batch_io::{
    expand_batch_pattern, extract_clipboard_entries, normalize_url_for_dedup, parse_ef2,
    parse_import_file, parse_txt_urls, serialize_ef2, serialize_txt_urls, BatchTransferEntry,
    DEFAULT_MAX_BATCH_ITEMS,
};
pub use framing::{
    read_frame_async, read_frame_sync, write_frame_async, write_frame_sync, FrameError,
    MAX_NATIVE_MESSAGE_BYTES,
};
pub use protocol::{
    default_max_retries, default_preferred_translate_languages, default_queue_id,
    default_retry_interval_secs, default_sync_interval_mins, filter_non_sensitive_headers,
    has_sidecar_subtitles, is_active_task_status, is_sensitive_header_name, ActiveMediaScopeDto,
    AntivirusPresetDto, ApprovePluginPermissionsRequest, AuthStatus, BatchDownloadItem,
    BilibiliPublishMetadata, CaptureEnrichRequestDto, CaptureEnrichResponseDto, CaptureFieldScope,
    CaptureFieldSourceDto, CaptureFieldSourceKind, CaptureMediaCandidateDto, CaptureRuleDto,
    CaptureSubtitleCandidateDto, CategoryRule, CompleteManualPublishRequest,
    CreatePublishAccountRequest, DouyinPublishMetadata, DouyinVideoListResult, DownloadOfferDto,
    DownSubSessionDto, DownloadSubtitlesRequest, DownloadSubtitlesResult,
    DownloadVideoWithSubtitlesRequest, DuplicateUrlAction, Envelope, ExternalToolKindDto,
    ExternalToolProgressEvent, ExternalToolStatusDto, ExternalToolsSettings,
    FetchSubtitlesFromUrlRequest, GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto,
    GrabberProjectStatusDto, GrabberResourceDto, GrabberTemplateDto, HealthDiagnosticsDto,
    ImportPluginRequest, InstallExternalToolRequest, ListDouyinVideosRequest,
    LogoutPublishAccountRequest, MediaProbeResultDto, MediaSelectionDto, MediaVariantDto,
    MessageBody, NativeHostStatusDto, OfferAction, OfferDownloadRequest, OpenDownSubRequest, PluginActionResultDto,
    PluginAfterDownloadRequestDto, PluginAfterDownloadResponseDto, PluginBeforeDownloadRequestDto,
    PluginBeforeDownloadResponseDto, PluginCapability, PluginFsPermissionDto,
    PluginNetworkPermissionDto, PluginPermissionsDto, PluginProcessPermissionDto,
    PluginPublishPermissionDto, PluginResolveUrlRequestDto, PluginResolveUrlResponseDto,
    PluginResolveUrlResultDto, PluginRuntimeKind, PluginSourceKind, PluginStatus,
    PluginSubtitleFetchRequestDto, PluginSubtitleFetchResponseDto, PluginSubtitleTrackPayloadDto,
    PluginSummaryDto, PluginTransferCanHandleRequestDto, PluginTransferCanHandleResponseDto,
    PluginTransferExecuteRequestDto, PluginTransferExecuteResponseDto, PluginTransferProgressDto,
    PluginTrustTier, PluginsListPayload, PublishAccountAuthEvent, PublishAccountDto,
    PublishAdapterKind,
    PublishContentKind, PublishDraftPromptEvent, PublishPlatform, PublishTaskDto,
    PublishTaskMetadata, PublishTaskStatus, PublishTaskTargetDraft, QueueCompletionAction,
    QueueDto, QueueScheduleDto, QueueType, RefreshPublishAccountRequest, RemuxBackendPreference,
    RevokePluginPermissionsRequest, SegmentDto, SetExternalToolPathRequest,
    SetPluginEnabledRequest, SiteRule, StartPublishAccountLoginRequest, SubmitPublishDraftRequest,
    SubtitleAttachmentsConfigDto, SubtitleDeliveryMode, SubtitleOutputFormatDto,
    SubtitlePreferences, SubtitleProtocolKind, SubtitleSourceKind, SubtitleTrackDto,
    SubtitlesDetectedPayload, TaskCompletionAction, TaskStatusDto, TaskTraceEventDto,
    TaskTracePayload, ToolPathSourceDto,
    UpdatePluginSettingsRequest, UpdatePublishAccountRequest, ZipEntryInfoDto,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, DEFAULT_MAX_RETRIES, DEFAULT_RETRY_INTERVAL_SECS,
    DEFAULT_SYNC_INTERVAL_MINS, DEFAULT_WS_PORT, MAIN_QUEUE_ID, NATIVE_HOST_NAME, PROTOCOL_VERSION,
    WINDOWS_PIPE_NAME,
};
pub use settings::{
    default_capture_extensions, default_download_dir, default_excluded_domains,
    default_media_panel_extensions, default_user_agent, AppSettings, ConflictPolicy,
    DownloadQuotaConfig, DuplicateUrlPolicy, HostConnectionRule, ManualProxySpec,
    MediaPanelSettings, PerProtocolProxies, SiteLogin, SoundEventConfig, SoundEventsSettings,
    UiPreferences, REDACTED_SECRET,
};
