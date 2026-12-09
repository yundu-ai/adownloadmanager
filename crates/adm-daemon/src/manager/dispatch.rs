use adm_core::{
    extract_host, matches_host_pattern, resolve_max_connections, HostConnectionRule, HttpAuth,
    ProxyConfig,
};
use adm_ipc::{Envelope, MessageBody, RemuxBackendPreference, PROTOCOL_VERSION};
use adm_media::RemuxBackend;
use adm_store::AppSettings;
use tracing::info;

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
        let host = extract_host(url)?;
        let cfg = self.settings().await;
        let mut best: Option<(u8, usize, HttpAuth)> = None;
        for login in &cfg.site_logins {
            let pat = login.pattern.trim().to_ascii_lowercase();
            if !matches_host_pattern(&pat, &host) {
                continue;
            }
            let (rank, spec) = if pat == "*" {
                (0u8, 0usize)
            } else if let Some(s) = pat.strip_prefix("*.") {
                (1u8, s.len())
            } else {
                (2u8, pat.len())
            };
            let better = match &best {
                None => true,
                Some((br, bs, _)) => (rank, spec) > (*br, *bs),
            };
            if better {
                let mut auth = HttpAuth::new(login.username.clone(), login.password.clone());
                auth.domain = login.domain.clone();
                best = Some((rank, spec, auth));
            }
        }
        best.map(|(_, _, a)| a)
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
                MessageBody::Welcome {
                    protocol_version: PROTOCOL_VERSION,
                    daemon_version: env!("CARGO_PKG_VERSION").to_string(),
                    ws_url: format!("ws://127.0.0.1:{}", self.ws_port),
                    auth_token: self.auth_token.clone(),
                    capture_extensions: cfg.capture_extensions,
                    excluded_domains: cfg.excluded_domains,
                }
            }
            MessageBody::Ping => MessageBody::Pong,
            MessageBody::OfferDownload {
                url,
                final_url,
                filename,
                referer,
                cookies,
                user_agent,
                mut headers,
                method,
                post_body_b64,
                ..
            } => {
                let target_url = final_url.unwrap_or(url);
                if let Some(r) = referer {
                    headers.insert("Referer".into(), r);
                }
                if let Some(c) = cookies {
                    headers.insert("Cookie".into(), c);
                }
                if let Some(ua) = user_agent {
                    headers.insert("User-Agent".into(), ua);
                }
                let fname = filename
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| infer_name_from_url(&target_url));
                let task_id = self
                    .spawn_file_download_with_options(
                        target_url,
                        fname,
                        headers,
                        None,
                        None,
                        None,
                        method,
                        post_body_b64,
                    )
                    .await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(task_id),
                    reason: None,
                }
            }
            MessageBody::DownloadFile {
                url,
                filename,
                headers,
                max_connections,
                speed_limit_bps,
                conflict_policy,
                method,
                post_body_b64,
            } => {
                let fname = filename
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| infer_name_from_url(&url));
                let task_id = self
                    .spawn_file_download_with_options(
                        url,
                        fname,
                        headers,
                        max_connections,
                        speed_limit_bps.filter(|&r| r > 0),
                        conflict_policy,
                        method,
                        post_body_b64,
                    )
                    .await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(task_id),
                    reason: None,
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
            MessageBody::DownloadMedia {
                manifest_url,
                filename,
                headers,
                remux_backend,
            } => {
                let raw_name = filename.unwrap_or_default();
                let backend = to_remux_backend(remux_backend);
                let task_id = self
                    .spawn_media_download(manifest_url, raw_name, headers, backend)
                    .await;
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(task_id),
                    reason: None,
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
            MessageBody::GetSettings => {
                let settings = self.settings().await;
                let resolved_proxy = self.resolved_proxy_label().await;
                MessageBody::SettingsSnapshot {
                    settings,
                    resolved_proxy,
                }
            }
            MessageBody::UpdateSettings { settings } => match self.apply_settings(settings).await {
                Ok(_) => {
                    let current = self.settings().await;
                    let resolved_proxy = self.resolved_proxy_label().await;
                    let event = MessageBody::SettingsUpdated {
                        settings: current.clone(),
                        resolved_proxy: resolved_proxy.clone(),
                    };
                    let _ = self
                        .events_tx
                        .send(Envelope::request(self.next_seq(), event.clone()));
                    event
                }
                Err(e) => MessageBody::Error {
                    code: "settings_apply_failed".into(),
                    message: e.to_string(),
                },
            },
            MessageBody::ListCategories => MessageBody::CategoryList {
                categories: self.list_categories(),
            },
            MessageBody::UpsertCategory { category } => match self.upsert_category(category) {
                Ok(categories) => MessageBody::CategoryList { categories },
                Err(message) => MessageBody::Error {
                    code: "category_upsert_failed".into(),
                    message,
                },
            },
            MessageBody::DeleteCategory { id } => match self.delete_category(&id) {
                Ok(categories) => MessageBody::CategoryList { categories },
                Err(message) => MessageBody::Error {
                    code: "category_delete_failed".into(),
                    message,
                },
            },
            MessageBody::SetGlobalSpeedLimiter {
                enabled,
                limit_kbps,
            } => {
                let settings = self.set_global_speed_limiter(enabled, limit_kbps).await;
                let resolved_proxy = self.resolved_proxy_label().await;
                let event = MessageBody::SettingsUpdated {
                    settings,
                    resolved_proxy,
                };
                let _ = self
                    .events_tx
                    .send(Envelope::request(self.next_seq(), event.clone()));
                event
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
            MessageBody::FocusGui => {
                let _ = self
                    .events_tx
                    .send(Envelope::request(self.next_seq(), MessageBody::FocusGui));
                MessageBody::Ack {
                    ok: true,
                    message: Some("focus requested".into()),
                }
            }
            other => MessageBody::Error {
                code: "unexpected_message".into(),
                message: format!("daemon cannot handle client message: {other:?}"),
            },
        };

        Envelope::reply(reply_seq, env.seq, body)
    }
}
