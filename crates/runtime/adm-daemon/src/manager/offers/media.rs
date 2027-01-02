//! Media stream & paired split A/V support for Download Offers.

use adm_ipc::{ConflictPolicy, MediaSelectionDto, MessageBody, RemuxBackendPreference};
use adm_media::RemuxBackend;
use std::collections::HashMap;
use std::path::PathBuf;

use crate::manager::offers::PendingOffer;
use crate::manager::prefetch::PrefetchHandoff;
use crate::manager::spawn::FileDownloadParams;
use crate::manager::spawn_media::MediaDownloadParams;
use crate::manager::DownloadManager;

pub(crate) fn detect_media_offer_mode(
    url: &str,
    selection: Option<&MediaSelectionDto>,
    plugin_executor_mode: Option<&str>,
) -> Option<&'static str> {
    if let Some(mode) = plugin_executor_mode {
        return Some(if mode == "ytdlp" { "ytdlp" } else { "plugin_executor" });
    }
    if selection.is_some_and(|s| s.audio_url.as_deref().is_some_and(|u| !u.trim().is_empty())) {
        return Some("paired_av");
    }
    if crate::manager::is_media_manifest_url(url)
        || selection.is_some_and(|s| {
            s.video_id.is_some()
                || s.audio_id.is_some()
                || s.subtitle_id.is_some()
                || s.audio_only
        })
    {
        return Some("manifest");
    }
    None
}

pub(crate) fn remux_backend_from_pref(pref: Option<RemuxBackendPreference>) -> RemuxBackend {
    match pref.unwrap_or_default() {
        RemuxBackendPreference::Auto => RemuxBackend::Auto,
        RemuxBackendPreference::Native => RemuxBackend::NativePureRust,
        RemuxBackendPreference::Ffmpeg => RemuxBackend::FfmpegCopy,
    }
}

pub(crate) struct ConfirmedOfferSpawn {
    pub pending: PendingOffer,
    pub filename: String,
    pub headers: HashMap<String, String>,
    pub category_override: Option<String>,
    pub save_dir_override: Option<PathBuf>,
    pub queue_id: Option<String>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub start_paused: bool,
    pub known_total_bytes: Option<u64>,
    pub expected_checksum: Option<String>,
    pub description: Option<String>,
    pub prefetch_handoff: Option<PrefetchHandoff>,
}

impl DownloadManager {
    /// Run duplicate check and silent-mode fast path for a media OfferDownload.
    /// Returns `Some(decision)` when already handled (duplicate or silent mode started),
    /// or `None` when the offer should proceed to the confirmation dialog.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn try_handle_media_offer_fast_path(
        &self,
        target_url: &str,
        explicit_name: Option<String>,
        headers: &HashMap<String, String>,
        remux_backend: RemuxBackend,
        save_dir_override: Option<PathBuf>,
        media_selection: Option<MediaSelectionDto>,
        proxy_override: Option<String>,
        silent_mode: bool,
    ) -> Option<MessageBody> {
        let media_params = MediaDownloadParams {
            manifest_url: target_url.to_string(),
            filename: explicit_name.unwrap_or_default(),
            headers: headers.clone(),
            backend: remux_backend,
            speed_limit_bps: None,
            category_override: None,
            save_dir_override,
            queue_id: None,
            start_paused: false,
            expected_checksum: None,
            selection: media_selection,
            proxy_override,
            completion_action: None,
        };
        let media_params = match self.check_duplicate_media_and_handle(media_params).await {
            Ok(decision) => return Some(decision),
            Err(p) => p,
        };
        if silent_mode {
            let task_id = self.spawn_media_download_params(media_params).await;
            return Some(MessageBody::DownloadDecision {
                accepted: true,
                task_id: Some(task_id),
                reason: None,
                offer_id: None,
                pending_confirmation: false,
            });
        }
        None
    }

    /// Run duplicate check and silent-mode fast path for a direct file OfferDownload.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn try_handle_file_offer_fast_path(
        &self,
        target_url: &str,
        explicit_name: Option<String>,
        headers: &HashMap<String, String>,
        normalized_method: &str,
        post_body_b64: Option<String>,
        save_dir_override: Option<PathBuf>,
        file_size: Option<u64>,
        proxy_override: Option<String>,
        browser_download_id: Option<i64>,
        subtitle_attachments: Option<adm_ipc::SubtitleAttachmentsConfigDto>,
        silent_mode: bool,
    ) -> Option<MessageBody> {
        let dup_params = FileDownloadParams {
            url: target_url.to_string(),
            filename: explicit_name
                .clone()
                .unwrap_or_else(|| crate::manager::infer_name_from_url(target_url)),
            has_explicit_filename: explicit_name.is_some(),
            headers: headers.clone(),
            explicit_max_connections: None,
            speed_limit_bps: None,
            conflict_policy: None,
            method: Some(normalized_method.to_string()),
            post_body_b64,
            category_override: None,
            save_dir_override,
            queue_id: None,
            start_paused: false,
            known_total_bytes: file_size,
            expected_checksum: None,
            description: None,
            proxy_override,
            completion_action: None,
            prefetch_handoff: None,
            subtitle_attachments,
        };
        let dup_params = match self
            .check_duplicate_and_handle(dup_params, true, browser_download_id)
            .await
        {
            Ok(decision) => return Some(decision),
            Err(p) => p,
        };
        if silent_mode {
            let task_id = self.spawn_file_download_params(dup_params).await;
            return Some(MessageBody::DownloadDecision {
                accepted: true,
                task_id: Some(task_id),
                reason: None,
                offer_id: None,
                pending_confirmation: false,
            });
        }
        None
    }

    pub(crate) async fn spawn_confirmed_offer_task(&self, input: ConfirmedOfferSpawn) -> String {
        let ConfirmedOfferSpawn {
            pending,
            filename,
            headers,
            category_override,
            save_dir_override,
            queue_id,
            conflict_policy,
            start_paused,
            known_total_bytes,
            expected_checksum,
            description,
            prefetch_handoff,
        } = input;

        if pending.is_media_offer {
            return self
                .spawn_media_download_params(MediaDownloadParams {
                    manifest_url: pending.dto.url,
                    filename,
                    headers,
                    backend: pending.remux_backend,
                    speed_limit_bps: None,
                    category_override,
                    save_dir_override,
                    queue_id,
                    start_paused,
                    expected_checksum,
                    selection: pending.media_selection,
                    proxy_override: pending.proxy_override,
                    completion_action: None,
                })
                .await;
        }
        let subtitle_attachments = pending
            .media_selection
            .and_then(|s| s.subtitle_attachments)
            .filter(|a| !a.tracks.is_empty());
        self.spawn_file_download_params(FileDownloadParams {
            url: pending.dto.url,
            filename,
            has_explicit_filename: true,
            headers,
            explicit_max_connections: None,
            speed_limit_bps: None,
            conflict_policy,
            method: Some(pending.dto.method),
            post_body_b64: pending.post_body_b64,
            category_override,
            save_dir_override,
            queue_id,
            start_paused,
            known_total_bytes,
            expected_checksum,
            description,
            proxy_override: pending.proxy_override,
            completion_action: None,
            prefetch_handoff,
            subtitle_attachments,
        })
        .await
    }
}
