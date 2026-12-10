use adm_core::{
    resolve_max_connections, select_best_host_match, HostConnectionRule, HttpAuth, ProxyConfig,
};
use adm_ipc::{Envelope, MessageBody, RemuxBackendPreference, PROTOCOL_VERSION};
use adm_media::RemuxBackend;
use adm_store::AppSettings;
use tracing::info;

use super::offers::{OfferInput, OfferResponseInput};
use super::refresh::RefreshCompletionInput;
use super::task_ops::UpdateTaskPropertiesInput;
use super::{infer_name_from_url, DownloadManager};

pub(crate) fn proxy_config_from_settings(s: &AppSettings) -> ProxyConfig {
    match s.proxy_mode.as_str() {
        "direct" => ProxyConfig::Direct,
        "manual" => s
            .manual_proxy_url()
            .map(ProxyConfig::Custom)
            .unwrap_or(ProxyConfig::Direct),
        _ => ProxyConfig::System,
    }
}

fn to_remux_backend(pref: RemuxBackendPreference) -> RemuxBackend {
    match pref {
        RemuxBackendPreference::Auto => RemuxBackend::Auto,
        RemuxBackendPreference::Native => RemuxBackend::NativePureRust,
        RemuxBackendPreference::Ffmpeg => RemuxBackend::FfmpegCopy,
    }
}

impl DownloadManager {
    pub async fn resolve_effective_connections(
        &self,
        url: &str,
        explicit: Option<usize>,
    ) -> usize {
        let cfg = self.settings().await;
        let rules: Vec<HostConnectionRule> = cfg
            .host_connection_rules
            .iter()
            .map(|r| HostConnectionRule::new(r.pattern.clone(), r.max_connections))
            .collect();
        resolve_max_connections(url, cfg.default_max_connections, explicit, &rules)
    }

    pub async fn resolve_site_auth(&self, url: &str) -> Option<HttpAuth> {
        let cfg = self.settings().await;
        let login = select_best_host_match(url, &cfg.site_logins, |l| l.pattern.as_str())?;
        let mut auth = HttpAuth::new(login.username.clone(), login.password.clone());
        auth.domain = login.domain.clone();
        Some(auth)
    }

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
                MessageBody::Welcome {
                    protocol_version: PROTOCOL_VERSION,
                    daemon_version: env!("CARGO_PKG_VERSION").to_string(),
                    ws_url: format!("ws://127.0.0.1:{}", self.ws_port),
                    auth_token: self.auth_token.clone(),
                    capture_extensions: cfg.capture_extensions,
                    excluded_domains: cfg.excluded_domains,
                    site_rules,
                    media_auto_best_quality: cfg.media_auto_best_quality,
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
                expected_checksum,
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
                        expected_checksum,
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
            } => {
                let fname = filename
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| infer_name_from_url(&url));
                let task_id = self
                    .spawn_file_download_params(super::spawn::FileDownloadParams {
                        url,
                        filename: fname,
                        headers,
                        explicit_max_connections: max_connections,
                        speed_limit_bps: speed_limit_bps.filter(|&r| r > 0),
                        conflict_policy,
                        method,
                        post_body_b64,
                        category_override: None,
                        save_dir_override: None,
                        queue_id: None,
                        start_paused: false,
                        known_total_bytes: None,
                        expected_checksum: expected_checksum
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty()),
                    })
                    .await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(task_id),
                    reason: None,
                    offer_id: None,
                    pending_confirmation: false,
                }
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
            } => match self
                .probe_media_manifest(&manifest_url, &headers, page_title.as_deref())
                .await
            {
                Ok(result) => MessageBody::MediaProbeResult { result },
                Err(message) => MessageBody::Error {
                    code: "probe_media_failed".into(),
                    message,
                },
            },
            MessageBody::DownloadMedia {
                manifest_url,
                filename,
                headers,
                remux_backend,
                selection,
            } => {
                let raw_name = filename.unwrap_or_default();
                let backend = to_remux_backend(remux_backend);
                let task_id = self
                    .spawn_media_download_params(super::spawn_media::MediaDownloadParams {
                        manifest_url,
                        filename: raw_name,
                        headers,
                        backend,
                        speed_limit_bps: None,
                        category_override: None,
                        save_dir_override: None,
                        queue_id: None,
                        start_paused: false,
                        expected_checksum: None,
                        selection,
                    })
                    .await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(task_id),
                    reason: None,
                    offer_id: None,
                    pending_confirmation: false,
                }
            }
            MessageBody::ListTasks => MessageBody::TaskList {
                tasks: self.list_tasks_snapshot().await,
            },
            MessageBody::ListQueues => MessageBody::QueueList {
                queues: self.list_queues_snapshot().await,
            },
            MessageBody::UpdateQueue {
                queue_id,
                max_concurrent,
            } => match self.update_queue(&queue_id, max_concurrent).await {
                Some(queues) => MessageBody::QueueList { queues },
                None => MessageBody::Error {
                    code: "queue_not_found".into(),
                    message: format!("unknown queue_id: {queue_id}"),
                },
            },
            MessageBody::StartQueue { queue_id } => match self.start_queue(&queue_id).await {
                Some(queues) => MessageBody::QueueList { queues },
                None => MessageBody::Error {
                    code: "queue_not_found".into(),
                    message: format!("unknown queue_id: {queue_id}"),
                },
            },
            MessageBody::StopQueue { queue_id } => match self.stop_queue(&queue_id).await {
                Some(queues) => MessageBody::QueueList { queues },
                None => MessageBody::Error {
                    code: "queue_not_found".into(),
                    message: format!("unknown queue_id: {queue_id}"),
                },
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
            } => match self
                .complete_address_refresh(RefreshCompletionInput {
                    task_id,
                    new_url,
                    headers,
                    referer,
                    cookies,
                    user_agent,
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
                referer,
                description,
                headers,
                speed_limit_bps,
                expected_checksum,
            } => match self
                .update_task_properties(UpdateTaskPropertiesInput {
                    task_id,
                    url,
                    filename,
                    referer,
                    description,
                    headers,
                    speed_limit_bps,
                    expected_checksum,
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
