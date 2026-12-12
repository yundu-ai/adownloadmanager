use adm_core::{is_ftp_url, probe_request, ProbeInfo};
use adm_ipc::{
    ConflictPolicy, DownloadOfferDto, Envelope, MessageBody, OfferAction, MAIN_QUEUE_ID,
};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::Method;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

use super::offer_finalize::{OfferPrefetchResolution, StartNowPrefetchCtx};
use super::prefetch::{PrefetchHandle, PrefetchHandoff};
use super::spawn::FileDownloadParams;
use super::{infer_name_from_url, is_media_manifest_url, DownloadManager};

pub struct PendingOffer {
    pub dto: DownloadOfferDto,
    pub headers: HashMap<String, String>,
    pub post_body_b64: Option<String>,
    pub proxy_override: Option<String>,
    pub(crate) prefetch: Option<PrefetchHandle>,
}

pub struct OfferInput {
    pub browser_download_id: Option<i64>,
    pub url: String,
    pub final_url: Option<String>,
    pub filename: Option<String>,
    pub mime: Option<String>,
    pub file_size: Option<u64>,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub headers: HashMap<String, String>,
    pub method: Option<String>,
    pub post_body_b64: Option<String>,
    pub proxy_override: Option<String>,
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
}

impl DownloadManager {
    pub async fn handle_offer_download(&self, mut input: OfferInput) -> MessageBody {
        let target_url = input.final_url.unwrap_or(input.url);
        let offered_kind = if is_media_manifest_url(&target_url) {
            "media"
        } else {
            "file"
        };
        if let Some((refresh_tid, refresh_kind)) = self.active_refresh_target().await {
            if refresh_kind == offered_kind {
                if let Ok(tid) = self
                    .complete_address_refresh(super::refresh::RefreshCompletionInput {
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

        let mut save_dir_override: Option<PathBuf> = None;
        if let Some(k) = input
            .headers
            .keys()
            .find(|k| k.eq_ignore_ascii_case("x-adm-save-dir"))
            .cloned()
        {
            if let Some(v) = input.headers.remove(&k) {
                let trimmed = v.trim();
                if !trimmed.is_empty() {
                    save_dir_override = Some(PathBuf::from(trimmed));
                }
            }
        }

        let explicit_offer_name = input
            .filename
            .clone()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let dup_params = FileDownloadParams {
            url: target_url.clone(),
            filename: explicit_offer_name
                .clone()
                .unwrap_or_else(|| infer_name_from_url(&target_url)),
            has_explicit_filename: explicit_offer_name.is_some(),
            headers: input.headers.clone(),
            explicit_max_connections: None,
            speed_limit_bps: None,
            conflict_policy: None,
            method: Some(normalized_method.clone()),
            post_body_b64: input.post_body_b64.clone(),
            category_override: None,
            save_dir_override: save_dir_override.clone(),
            queue_id: None,
            start_paused: false,
            known_total_bytes: input.file_size,
            expected_checksum: None,
            description: None,
            proxy_override: proxy_override.clone(),
            completion_action: None,
            prefetch_handoff: None,
            subtitle_attachments: None,
        };
        let dup_params = match self
            .check_duplicate_and_handle(dup_params, true, input.browser_download_id)
            .await
        {
            Ok(decision) => return decision,
            Err(p) => p,
        };

        let settings = self.settings().await;
        if settings.silent_download_mode {
            let task_id = self.spawn_file_download_params(dup_params).await;
            return MessageBody::DownloadDecision {
                accepted: true,
                task_id: Some(task_id),
                reason: None,
                offer_id: None,
                pending_confirmation: false,
            };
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
            && !is_ftp_url(&target_url);

        if eligible_http_get {
            let client = match proxy_override.as_deref().and_then(|ov| {
                super::routing::build_client_with_proxy_override(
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

        let task_kind = if is_media_manifest_url(&target_url) {
            "media"
        } else {
            "file"
        };
        let (category, resolved_save_dir) = self
            .resolve_category_and_dir(&target_url, &filename, task_kind)
            .await;
        let save_dir = save_dir_override.unwrap_or(resolved_save_dir);

        let offer_id = Uuid::new_v4().to_string();
        let prefetch = self
            .maybe_spawn_offer_prefetch(
                eligible_http_get && settings.offer_prefetch_enabled,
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
        };

        self.pending_offers.write().await.insert(
            offer_id.clone(),
            PendingOffer {
                dto: dto.clone(),
                headers: input.headers,
                post_body_b64: input.post_body_b64,
                proxy_override,
                prefetch,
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
        let Some(pending) = self.pending_offers.write().await.remove(&req.offer_id) else {
            return false;
        };

        let browser_download_id = pending.dto.browser_download_id;
        match req.action {
            OfferAction::Reject => {
                if let Some(handle) = pending.prefetch {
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
                    .unwrap_or(pending.dto.filename);
                let filename = sanitize_task_filename(&raw_filename);
                let category_override = req
                    .category
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or(Some(pending.dto.category));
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
                    .or(Some(pending.dto.queue_id));
                let conflict_policy = req.conflict_policy.or(Some(pending.dto.conflict_policy));
                let trim_opt = |v: Option<String>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                let description = trim_opt(req.description);
                let expected_checksum = trim_opt(req.expected_checksum);

                let mut prefetch_handoff: Option<PrefetchHandoff> = None;
                let mut known_total_bytes = pending.dto.file_size;

                if req.action == OfferAction::DownloadLater {
                    if let Some(handle) = pending.prefetch {
                        handle.abort_and_cleanup().await;
                    }
                } else if let Some(handle) = pending.prefetch {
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

                let task_id = self
                    .spawn_file_download_params(FileDownloadParams {
                        url: pending.dto.url,
                        filename,
                        has_explicit_filename: true,
                        headers: pending.headers,
                        explicit_max_connections: None,
                        speed_limit_bps: None,
                        conflict_policy,
                        method: Some(pending.dto.method),
                        post_body_b64: pending.post_body_b64,
                        category_override,
                        save_dir_override,
                        queue_id,
                        start_paused: req.action == OfferAction::DownloadLater,
                        known_total_bytes,
                        expected_checksum,
                        description,
                        proxy_override: pending.proxy_override,
                        completion_action: None,
                        prefetch_handoff,
                        subtitle_attachments: None,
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

fn to_header_map(headers: &HashMap<String, String>) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            map.insert(name, val);
        }
    }
    map
}

pub(crate) fn sanitize_task_filename(raw: &str) -> String {
    let clean = adm_core::probe::sanitize_filename(raw);
    if clean.is_empty() || clean == "." || clean == ".." {
        "download.bin".to_string()
    } else {
        clean
    }
}
