use adm_core::{is_ftp_url, probe_request, ProbeInfo};
use adm_ipc::{
    ConflictPolicy, DownloadOfferDto, Envelope, MediaSelectionDto, MessageBody, OfferAction,
    OfferDownloadRequest, MAIN_QUEUE_ID,
};
use adm_media::RemuxBackend;
use reqwest::header::HeaderMap;
use reqwest::Method;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

use crate::manager::offer_finalize::{to_header_map, OfferPrefetchResolution, StartNowPrefetchCtx};
use crate::manager::offer_media::{detect_media_offer_mode, remux_backend_from_pref, ConfirmedOfferSpawn};
use crate::manager::prefetch::{PrefetchHandle, PrefetchHandoff};
use crate::manager::{infer_name_from_url, is_media_manifest_url, DownloadManager};

pub type OfferInput = OfferDownloadRequest;

pub struct PendingOffer {
    pub dto: DownloadOfferDto,
    pub headers: HashMap<String, String>,
    pub post_body_b64: Option<String>,
    pub proxy_override: Option<String>,
    pub(crate) prefetch: Option<PrefetchHandle>,
    pub media_selection: Option<MediaSelectionDto>,
    pub remux_backend: RemuxBackend,
    pub is_media_offer: bool,
}

pub struct OfferResponseInput {
    pub offer_id: String,
    pub action: OfferAction,
    pub filename: Option<String>,
    pub category: Option<String>,
    pub save_dir: Option<String>,
    pub queue_id: Option<String>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub description: Option<String>,
    pub expected_checksum: Option<String>,
    pub open_publish_draft_on_complete: bool,
}

impl DownloadManager {
    pub async fn handle_offer_download(&self, mut input: OfferInput) -> MessageBody {
        let target_url = input.final_url.unwrap_or(input.url);
        let plugin_exec_match = self.probe_transfer_executor(&target_url, &input.headers);
        let plugin_exec_mode = plugin_exec_match
            .as_ref()
            .and_then(|(_, resp)| resp.mode.as_deref())
            .or_else(|| plugin_exec_match.as_ref().map(|_| "plugin_executor"));
        let offered_kind =
            if is_media_manifest_url(&target_url) || plugin_exec_match.is_some() {
                "media"
            } else {
                "file"
            };
        if let Some((refresh_tid, refresh_kind)) = self.active_refresh_target().await {
            if refresh_kind == offered_kind {
                if let Ok(tid) = self
                    .complete_address_refresh(crate::manager::refresh::RefreshCompletionInput {
                        task_id: refresh_tid,
                        new_url: target_url,
                        headers: input.headers,
                        referer: input.referer,
                        cookies: input.cookies,
                        user_agent: input.user_agent,
                        method: input.method,
                        post_body_b64: input.post_body_b64,
                    })
                    .await
                {
                    return MessageBody::DownloadDecision {
                        accepted: true,
                        task_id: Some(tid),
                        reason: Some("address refreshed".into()),
                        offer_id: None,
                        pending_confirmation: false,
                    };
                }
                return MessageBody::DownloadDecision {
                    accepted: false,
                    task_id: None,
                    reason: Some("address refresh failed".into()),
                    offer_id: None,
                    pending_confirmation: false,
                };
            }
        }

        if let Some(r) = input.referer.clone() {
            input.headers.insert("Referer".into(), r);
        }
        if let Some(c) = input.cookies {
            input.headers.insert("Cookie".into(), c);
        }
        if let Some(ua) = input.user_agent {
            input.headers.insert("User-Agent".into(), ua);
        }

        let normalized_method = input
            .method
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| "GET".to_string());

        let proxy_override = input
            .proxy_override
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let save_dir_override =
            crate::manager::offer_finalize::take_internal_save_dir_header(&mut input.headers);
        let (category_override, subdirectory) = crate::manager::plugins::normalize_offer_enrichment(
            &mut input.headers,
            input.category.as_deref(),
            input.subdirectory.as_deref(),
        );

        let explicit_offer_name = input
            .filename
            .clone()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let media_mode =
            detect_media_offer_mode(&target_url, input.media_selection.as_ref(), plugin_exec_mode);
        let is_media_offer = media_mode.is_some();
        let remux_backend = remux_backend_from_pref(input.remux_backend);
        let subtitle_attachments = input
            .media_selection
            .as_ref()
            .and_then(|s| s.subtitle_attachments.clone())
            .filter(|a| !a.tracks.is_empty());

        let settings = self.settings().await;
        if is_media_offer {
            if let Some(decision) = self
                .try_handle_media_offer_fast_path(
                    &target_url,
                    explicit_offer_name.clone(),
                    &input.headers,
                    remux_backend,
                    save_dir_override.clone(),
                    input.media_selection.clone(),
                    proxy_override.clone(),
                    settings.silent_download_mode,
                )
                .await
            {
                return decision;
            }
        } else if let Some(decision) = self
            .try_handle_file_offer_fast_path(
                &target_url,
                explicit_offer_name.clone(),
                &input.headers,
                &normalized_method,
                input.post_body_b64.clone(),
                save_dir_override.clone(),
                input.file_size,
                proxy_override.clone(),
                input.browser_download_id,
                subtitle_attachments,
                settings.silent_download_mode,
            )
            .await
        {
            return decision;
        }

        // Probe remote metadata before showing the Download Offer dialog (GET direct files only;
        // never double-submit POST form requests).
        let mut probed_size = input.file_size;
        let mut probed_supports_range: Option<bool> = None;
        let mut probed_filename: Option<String> = None;
        let mut probed_mime = input.mime.clone();
        let mut probed_info: Option<ProbeInfo> = None;
        let mut probed_stream: Option<reqwest::Response> = None;
        let mut offer_client: Option<reqwest::Client> = None;
        let mut offer_auth = None;
        let mut offer_headers_map: Option<HeaderMap> = None;

        let eligible_http_get = normalized_method == "GET"
            && !is_media_manifest_url(&target_url)
            && plugin_exec_match.is_none()
            && !is_ftp_url(&target_url);

        if eligible_http_get {
            let client = match proxy_override.as_deref().and_then(|ov| {
                crate::manager::routing::build_client_with_proxy_override(
                    ov,
                    &settings.proxy_bypass_list,
                    &settings.default_user_agent,
                )
            }) {
                Some(c) => c,
                None => self.current_engine().await.client().clone(),
            };
            let auth = self.resolve_site_auth(&target_url).await;
            let header_map = to_header_map(&input.headers);
            if let Ok(outcome) = probe_request(
                &client,
                &target_url,
                &Method::GET,
                None,
                &header_map,
                auth.as_ref(),
                Some(Duration::from_secs(3)),
            )
            .await
            {
                if outcome.info.total_size.is_some() {
                    probed_size = outcome.info.total_size;
                }
                probed_supports_range = Some(outcome.info.supports_range);
                if !outcome.info.suggested_filename.is_empty() {
                    probed_filename = Some(outcome.info.suggested_filename.clone());
                }
                if probed_mime.is_none() {
                    probed_mime = outcome.info.content_type.clone();
                }
                probed_info = Some(outcome.info);
                probed_stream = outcome.single_stream_response;
            }
            offer_client = Some(client);
            offer_auth = auth;
            offer_headers_map = Some(header_map);
        }

        let raw_filename = input
            .filename
            .filter(|s| !s.trim().is_empty())
            .or(probed_filename)
            .unwrap_or_else(|| infer_name_from_url(&target_url));
        let filename = sanitize_task_filename(&raw_filename);

        let task_kind = if is_media_offer { "media" } else { "file" };
        let (category, save_dir) = self
            .resolve_offer_category_and_dir(
                &target_url,
                &filename,
                task_kind,
                category_override,
                save_dir_override,
                subdirectory,
            )
            .await;

        let offer_id = Uuid::new_v4().to_string();
        let prefetch = self
            .maybe_spawn_offer_prefetch(
                eligible_http_get && !is_media_offer && settings.offer_prefetch_enabled,
                offer_id.clone(),
                offer_client,
                target_url.clone(),
                offer_headers_map.unwrap_or_else(|| to_header_map(&input.headers)),
                offer_auth,
                probed_info,
                probed_stream,
                settings.offer_prefetch_max_mb,
            )
            .await;
        let (prefetched_bytes, prefetch_status) = match prefetch.as_ref() {
            Some(h) => {
                let (b, st) = h.live_snapshot();
                (b, Some(st))
            }
            None => (0, None),
        };
        let now_secs = self.clock.read().unwrap().unix_secs();
        let dto = DownloadOfferDto {
            offer_id: offer_id.clone(),
            browser_download_id: input.browser_download_id,
            url: target_url,
            filename,
            mime: probed_mime,
            file_size: probed_size,
            supports_range: probed_supports_range,
            category,
            save_dir: save_dir.display().to_string(),
            queue_id: MAIN_QUEUE_ID.to_string(),
            conflict_policy: settings.conflict_policy,
            referer: input.referer,
            method: normalized_method,
            created_at: now_secs,
            prefetched_bytes,
            prefetch_status,
            is_media_stream: is_media_offer,
            media_mode: media_mode.map(str::to_string),
            plugin_metadata: input.plugin_metadata,
        };

        self.pending_offers.write().await.insert(
            offer_id.clone(),
            PendingOffer {
                dto: dto.clone(),
                headers: input.headers,
                post_body_b64: input.post_body_b64,
                proxy_override,
                prefetch,
                media_selection: input.media_selection,
                remux_backend,
                is_media_offer,
            },
        );

        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::DownloadOfferPending { offer: dto },
        ));

        if self.gui_client_count() == 0 {
            let _ = self.platform.launch_gui();
        }

        MessageBody::DownloadDecision {
            accepted: false,
            task_id: None,
            reason: Some("awaiting user confirmation".into()),
            offer_id: Some(offer_id),
            pending_confirmation: true,
        }
    }

    pub async fn list_pending_offers(&self) -> Vec<DownloadOfferDto> {
        self.expire_stale_offers().await;
        let guard = self.pending_offers.read().await;
        let mut out: Vec<DownloadOfferDto> = guard
            .values()
            .map(|p| {
                let mut dto = p.dto.clone();
                if let Some(handle) = &p.prefetch {
                    let (bytes, status) = handle.live_snapshot();
                    dto.prefetched_bytes = bytes;
                    dto.prefetch_status = Some(status);
                }
                dto
            })
            .collect();
        out.sort_by_key(|o| o.created_at);
        out
    }

    pub async fn respond_download_offer(&self, req: OfferResponseInput) -> bool {
        let Some(mut pending) = self.pending_offers.write().await.remove(&req.offer_id) else {
            return false;
        };

        let browser_download_id = pending.dto.browser_download_id;
        match req.action {
            OfferAction::Reject => {
                if let Some(handle) = pending.prefetch.take() {
                    handle.abort_and_cleanup().await;
                }
                let _ = self.events_tx.send(Envelope::request(
                    self.next_seq(),
                    MessageBody::DownloadOfferResolved {
                        offer_id: req.offer_id,
                        browser_download_id,
                        accepted: false,
                        action: OfferAction::Reject,
                        task_id: None,
                        reason: Some("rejected by user".into()),
                    },
                ));
                true
            }
            OfferAction::StartNow | OfferAction::DownloadLater => {
                let raw_filename = req
                    .filename
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| pending.dto.filename.clone());
                let filename = sanitize_task_filename(&raw_filename);
                let category_override = req
                    .category
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| Some(pending.dto.category.clone()));
                let save_dir_override = req
                    .save_dir
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from);
                if let (Some(cat_name), Some(explicit_dir)) =
                    (category_override.as_deref(), save_dir_override.as_deref())
                {
                    self.maybe_remember_category_dir(cat_name, explicit_dir)
                        .await;
                }
                let queue_id = req
                    .queue_id
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| Some(pending.dto.queue_id.clone()));
                let conflict_policy = req.conflict_policy.or(Some(pending.dto.conflict_policy));
                let trim_opt = |v: Option<String>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                let description = trim_opt(req.description);
                let expected_checksum = trim_opt(req.expected_checksum);

                let mut prefetch_handoff: Option<PrefetchHandoff> = None;
                let mut known_total_bytes = pending.dto.file_size;

                if req.action == OfferAction::DownloadLater {
                    if let Some(handle) = pending.prefetch.take() {
                        handle.abort_and_cleanup().await;
                    }
                } else if let Some(handle) = pending.prefetch.take() {
                    match self
                        .resolve_offer_prefetch_on_start(
                            handle,
                            StartNowPrefetchCtx {
                                url: pending.dto.url.clone(),
                                filename: filename.clone(),
                                headers: pending.headers.clone(),
                                method: pending.dto.method.clone(),
                                post_body_b64: pending.post_body_b64.clone(),
                                proxy_override: pending.proxy_override.clone(),
                                category_override: category_override.clone(),
                                save_dir_override: save_dir_override.clone(),
                                queue_id: queue_id.clone(),
                                conflict_policy,
                                description: description.clone(),
                                expected_checksum: expected_checksum.clone(),
                            },
                        )
                        .await
                    {
                        OfferPrefetchResolution::FinalizedTask(task_id) => {
                            let _ = self.events_tx.send(Envelope::request(
                                self.next_seq(),
                                MessageBody::DownloadOfferResolved {
                                    offer_id: req.offer_id,
                                    browser_download_id,
                                    accepted: true,
                                    action: req.action,
                                    task_id: Some(task_id),
                                    reason: None,
                                },
                            ));
                            return true;
                        }
                        OfferPrefetchResolution::Handoff {
                            handoff,
                            total_size,
                        } => {
                            known_total_bytes = Some(total_size);
                            prefetch_handoff = Some(handoff);
                        }
                        OfferPrefetchResolution::None => {}
                    }
                }

                let mut headers = pending.headers.clone();
                if req.open_publish_draft_on_complete {
                    headers.insert("X-ADM-Publish-Draft-On-Complete".into(), "1".into());
                }
                let task_id = self
                    .spawn_confirmed_offer_task(ConfirmedOfferSpawn {
                        pending,
                        filename,
                        headers,
                        category_override,
                        save_dir_override,
                        queue_id,
                        conflict_policy,
                        start_paused: req.action == OfferAction::DownloadLater,
                        known_total_bytes,
                        expected_checksum,
                        description,
                        prefetch_handoff,
                    })
                    .await;

                let _ = self.events_tx.send(Envelope::request(
                    self.next_seq(),
                    MessageBody::DownloadOfferResolved {
                        offer_id: req.offer_id,
                        browser_download_id,
                        accepted: true,
                        action: req.action,
                        task_id: Some(task_id),
                        reason: None,
                    },
                ));
                true
            }
        }
    }
}

pub(crate) use crate::manager::title::sanitize_task_filename;
