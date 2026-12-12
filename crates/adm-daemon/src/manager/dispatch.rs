use adm_ipc::{Envelope, MessageBody, PROTOCOL_VERSION};
use tracing::info;

use super::duplicates::DirectDownloadInput;
use super::offers::{OfferInput, OfferResponseInput};
use super::refresh::RefreshCompletionInput;
use super::task_ops::UpdateTaskPropertiesInput;
use super::DownloadManager;

impl DownloadManager {
    pub async fn handle_envelope(&self, env: Envelope) -> Envelope {
        let reply_seq = self.next_seq();
        let body = match env.body {
            MessageBody::Hello {
                client_version,
                browser,
                ..
            } => {
                info!(%client_version, %browser, "client connected");
                let cfg = self.settings().await;
                let (_, site_rules) = self
                    .store
                    .load_site_rules()
                    .unwrap_or_else(|_| (1, adm_store::default_site_rules()));
                let capture_rules = self.compile_active_capture_rules(&site_rules);
                MessageBody::Welcome {
                    protocol_version: PROTOCOL_VERSION,
                    daemon_version: env!("CARGO_PKG_VERSION").to_string(),
                    ws_url: format!("ws://127.0.0.1:{}", self.ws_port),
                    auth_token: self.auth_token.clone(),
                    capture_extensions: cfg.capture_extensions,
                    excluded_domains: cfg.excluded_domains,
                    site_rules,
                    capture_rules,
                    media_auto_best_quality: cfg.media_auto_best_quality,
                    force_capture_hotkey: cfg.force_capture_hotkey,
                    bypass_capture_hotkey: cfg.bypass_capture_hotkey,
                    media_panel: cfg.media_panel,
                    subtitle_preferences: cfg.subtitle_preferences,
                }
            }
            MessageBody::Ping => MessageBody::Pong,
            MessageBody::OfferDownload {
                browser_download_id,
                url,
                final_url,
                filename,
                mime,
                file_size,
                referer,
                cookies,
                user_agent,
                headers,
                method,
                post_body_b64,
                proxy_override,
                media_selection,
                remux_backend,
            } => {
                self.handle_offer_download(OfferInput {
                    browser_download_id,
                    url,
                    final_url,
                    filename,
                    mime,
                    file_size,
                    referer,
                    cookies,
                    user_agent,
                    headers,
                    method,
                    post_body_b64,
                    proxy_override,
                    media_selection,
                    remux_backend,
                })
                .await
            }
            MessageBody::RespondDownloadOffer {
                offer_id,
                action,
                filename,
                category,
                save_dir,
                queue_id,
                conflict_policy,
                description,
                expected_checksum,
                open_publish_draft_on_complete,
            } => {
                let ok = self
                    .respond_download_offer(OfferResponseInput {
                        offer_id,
                        action,
                        filename,
                        category,
                        save_dir,
                        queue_id,
                        conflict_policy,
                        description,
                        expected_checksum,
                        open_publish_draft_on_complete,
                    })
                    .await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "offer resolved".into()
                    } else {
                        "offer not found".into()
                    }),
                }
            }
            MessageBody::ListPendingOffers => MessageBody::PendingOffersList {
                offers: self.list_pending_offers().await,
            },
            MessageBody::DownloadFile {
                url,
                filename,
                headers,
                max_connections,
                speed_limit_bps,
                conflict_policy,
                method,
                post_body_b64,
                expected_checksum,
                proxy_override,
                save_dir,
                queue_id,
                start_now,
                completion_action,
            } => {
                self.handle_download_file(DirectDownloadInput {
                    url,
                    filename,
                    headers,
                    max_connections,
                    speed_limit_bps,
                    conflict_policy,
                    method,
                    post_body_b64,
                    expected_checksum,
                    proxy_override,
                    save_dir,
                    queue_id,
                    start_now,
                    completion_action,
                })
                .await
            }
            MessageBody::BatchDownloadFiles {
                items,
                queue_id,
                category,
            } => self.handle_batch_download(items, queue_id, category).await,
            MessageBody::BatchImportClipboard {
                text,
                queue_id,
                category,
                start_now,
            } => {
                self.handle_batch_import_clipboard(text, queue_id, category, start_now)
                    .await
            }
            MessageBody::ResolveDuplicateUrl { pending_id, action } => {
                self.resolve_duplicate_url(&pending_id, action).await
            }
            MessageBody::MediaDetected {
                tab_id,
                page_url,
                media_url,
                media_kind,
                ..
            } => {
                info!(tab_id, %media_kind, %media_url, %page_url, "sniffed media stream reported");
                MessageBody::Ack {
                    ok: true,
                    message: Some("media recorded".into()),
                }
            }
            MessageBody::ProbeMedia {
                manifest_url,
                headers,
                page_title,
            } => self.handle_probe_media(manifest_url, headers, page_title).await,
            MessageBody::DownloadMedia {
                manifest_url,
                filename,
                headers,
                remux_backend,
                selection,
                proxy_override,
                save_dir,
                queue_id,
                start_now,
                completion_action,
            } => {
                self.handle_download_media(
                    manifest_url,
                    filename,
                    headers,
                    remux_backend,
                    selection,
                    proxy_override,
                    save_dir,
                    queue_id,
                    start_now,
                    completion_action,
                )
                .await
            }
            MessageBody::StopLiveRecording { task_id } => {
                let ok = self.stop_live_recording(&task_id).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "stopping live recording and saving".into()
                    } else {
                        "active live recording not found".into()
                    }),
                }
            }
            MessageBody::SubtitlesDetected(payload) => {
                info!(
                    tab_id = payload.tab_id,
                    page_url = %payload.page_url,
                    tracks = payload.tracks.len(),
                    "sniffed subtitle tracks reported"
                );
                MessageBody::Ack {
                    ok: true,
                    message: Some("subtitles recorded".into()),
                }
            }
            MessageBody::DownloadSubtitles(req) => self.handle_download_subtitles(req).await,
            MessageBody::DownloadVideoWithSubtitles(req) => {
                self.handle_download_video_with_subtitles(req).await
            }
            MessageBody::FetchSubtitlesFromUrl(req) => {
                self.handle_fetch_subtitles_from_url(req).await
            }
            MessageBody::OpenDownSubFallback(req) => self.handle_open_downsub_fallback(req).await,
            MessageBody::ListTasks => MessageBody::TaskList {
                tasks: self.list_tasks_snapshot().await,
            },
            MessageBody::CancelTask { task_id } => {
                let ok = self.pause_task(&task_id).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok { "paused".into() } else { "not found".into() }),
                }
            }
            MessageBody::PauseAllTasks => {
                self.stop_all_tasks().await;
                MessageBody::Ack {
                    ok: true,
                    message: Some("all tasks paused".into()),
                }
            }
            MessageBody::ResumeTask { task_id } => {
                let ok = self.resume_task(&task_id).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "resumed".into()
                    } else {
                        "cannot resume".into()
                    }),
                }
            }
            MessageBody::RedownloadTask { task_id } => {
                let ok = self.redownload_task(&task_id).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "redownload started".into()
                    } else {
                        "task not found".into()
                    }),
                }
            }
            MessageBody::BeginAddressRefresh { task_id } => {
                match self.begin_address_refresh(&task_id).await {
                    Ok(()) => MessageBody::Ack {
                        ok: true,
                        message: Some("address refresh started".into()),
                    },
                    Err(message) => MessageBody::Error {
                        code: "address_refresh_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::CancelAddressRefresh { task_id } => {
                let ok = self.cancel_address_refresh(&task_id).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "address refresh cancelled".into()
                    } else {
                        "no active refresh for task".into()
                    }),
                }
            }
            MessageBody::CompleteAddressRefresh {
                task_id,
                new_url,
                headers,
                referer,
                cookies,
                user_agent,
                method,
                post_body_b64,
            } => match self
                .complete_address_refresh(RefreshCompletionInput {
                    task_id,
                    new_url,
                    headers,
                    referer,
                    cookies,
                    user_agent,
                    method,
                    post_body_b64,
                })
                .await
            {
                Ok(tid) => MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(tid),
                    reason: Some("address refreshed".into()),
                    offer_id: None,
                    pending_confirmation: false,
                },
                Err(message) => MessageBody::Error {
                    code: "address_refresh_failed".into(),
                    message,
                },
            },
            MessageBody::OpenTaskFile { task_id } => match self.open_task_file(&task_id).await {
                Ok(()) => MessageBody::Ack {
                    ok: true,
                    message: Some("opened file".into()),
                },
                Err(message) => MessageBody::Error {
                    code: "open_file_failed".into(),
                    message,
                },
            },
            MessageBody::RevealTaskInFolder { task_id } => {
                match self.reveal_task_in_folder(&task_id).await {
                    Ok(()) => MessageBody::Ack {
                        ok: true,
                        message: Some("revealed in folder".into()),
                    },
                    Err(message) => MessageBody::Error {
                        code: "reveal_folder_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::UpdateTaskProperties {
                task_id,
                url,
                filename,
                save_dir,
                referer,
                description,
                headers,
                speed_limit_bps,
                expected_checksum,
                force_sync_without_validator,
                ignore_quota,
            } => match self
                .update_task_properties(UpdateTaskPropertiesInput {
                    task_id,
                    url,
                    filename,
                    save_dir,
                    referer,
                    description,
                    headers,
                    speed_limit_bps,
                    expected_checksum,
                    force_sync_without_validator,
                    ignore_quota,
                })
                .await
            {
                Ok(()) => MessageBody::Ack {
                    ok: true,
                    message: Some("task properties updated".into()),
                },
                Err(message) => MessageBody::Error {
                    code: "update_task_properties_failed".into(),
                    message,
                },
            },
            MessageBody::VerifyTaskChecksum {
                task_id,
                expected_checksum,
                algorithm,
            } => match self
                .verify_task_checksum(&task_id, expected_checksum, algorithm)
                .await
            {
                Ok(res) => res,
                Err(message) => MessageBody::Error {
                    code: "verify_checksum_failed".into(),
                    message,
                },
            },
            MessageBody::MoveTask {
                task_id,
                category,
                queue_id,
            } => match self.move_task(&task_id, category, queue_id).await {
                Ok(()) => MessageBody::Ack {
                    ok: true,
                    message: Some("task moved".into()),
                },
                Err(message) => MessageBody::Error {
                    code: "move_task_failed".into(),
                    message,
                },
            },
            MessageBody::DeleteTask {
                task_id,
                delete_file,
            } => {
                let ok = self.delete_task(&task_id, delete_file).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok { "deleted".into() } else { "not found".into() }),
                }
            }
            MessageBody::DeleteAllTasks { delete_files } => {
                self.delete_all_tasks_with_files(delete_files).await;
                MessageBody::Ack {
                    ok: true,
                    message: Some("all tasks deleted".into()),
                }
            }
            MessageBody::SetTaskSpeedLimit { task_id, rate_bps } => {
                let ok = self.set_task_speed_limit(&task_id, rate_bps).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "task speed limit updated".into()
                    } else {
                        "task not found".into()
                    }),
                }
            }
            MessageBody::SetTaskCompletionAction { task_id, action } => {
                let ok = self.set_task_completion_action(&task_id, action).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "task completion action updated".into()
                    } else {
                        "task not found".into()
                    }),
                }
            }
            MessageBody::ResolveConflict { task_id, policy } => {
                let ok = self.resolve_conflict(&task_id, policy).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "conflict resolution applied".into()
                    } else {
                        "cannot resolve conflict".into()
                    }),
                }
            }
            other => self.handle_admin_message(other).await,
        };

        Envelope::reply(reply_seq, env.seq, body)
    }
}
