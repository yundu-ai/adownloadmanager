use adm_ipc::{BatchDownloadItem, Envelope, MessageBody, RemuxBackendPreference, SiteRule};
use adm_media::RemuxBackend;

use super::{infer_name_from_url, DownloadManager};

fn to_remux_backend(pref: RemuxBackendPreference) -> RemuxBackend {
    match pref {
        RemuxBackendPreference::Auto => RemuxBackend::Auto,
        RemuxBackendPreference::Native => RemuxBackend::NativePureRust,
        RemuxBackendPreference::Ffmpeg => RemuxBackend::FfmpegCopy,
    }
}

impl DownloadManager {
    pub(crate) async fn handle_batch_download(
        &self,
        items: Vec<BatchDownloadItem>,
        queue_id: Option<String>,
        category: Option<String>,
    ) -> MessageBody {
        let mut task_ids = Vec::with_capacity(items.len());
        for item in items {
            let url = item.url.trim().to_string();
            if url.is_empty() {
                continue;
            }
            let mut headers = item.headers;
            if let Some(r) = item.referer.filter(|s| !s.trim().is_empty()) {
                headers.insert("Referer".into(), r);
            }
            if let Some(c) = item.cookies.filter(|s| !s.trim().is_empty()) {
                headers.insert("Cookie".into(), c);
            }
            if let Some(ua) = item.user_agent.filter(|s| !s.trim().is_empty()) {
                headers.insert("User-Agent".into(), ua);
            }
            let fname = item
                .filename
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| infer_name_from_url(&url));
            let tid = self
                .spawn_file_download_params(super::spawn::FileDownloadParams {
                    url,
                    filename: fname,
                    headers,
                    explicit_max_connections: None,
                    speed_limit_bps: None,
                    conflict_policy: None,
                    method: None,
                    post_body_b64: None,
                    category_override: category.clone(),
                    save_dir_override: None,
                    queue_id: queue_id.clone(),
                    start_paused: false,
                    known_total_bytes: None,
                    expected_checksum: None,
                })
                .await;
            task_ids.push(tid);
        }
        MessageBody::BatchDownloadResult {
            accepted_count: task_ids.len(),
            task_ids,
        }
    }

    pub(crate) async fn handle_media_message(&self, body: MessageBody) -> MessageBody {
        match body {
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
            other => self.handle_admin_message(other).await,
        }
    }

    pub(crate) async fn broadcast_config_updated(&self) {
        let cfg = self.settings().await;
        let (_, site_rules) = self
            .store
            .load_site_rules()
            .unwrap_or_else(|_| (1, adm_store::default_site_rules()));
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::ConfigUpdated {
                capture_extensions: cfg.capture_extensions,
                excluded_domains: cfg.excluded_domains,
                site_rules,
                media_auto_best_quality: cfg.media_auto_best_quality,
                force_capture_hotkey: cfg.force_capture_hotkey,
            },
        ));
    }

    pub(crate) async fn handle_admin_message(&self, body: MessageBody) -> MessageBody {
        match body {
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
                    let current = self.settings().await.redacted();
                    let resolved_proxy = self.resolved_proxy_label().await;
                    let event = MessageBody::SettingsUpdated {
                        settings: current,
                        resolved_proxy,
                    };
                    let _ = self
                        .events_tx
                        .send(Envelope::request(self.next_seq(), event.clone()));
                    self.broadcast_config_updated().await;
                    event
                }
                Err(e) => MessageBody::Error {
                    code: "settings_apply_failed".into(),
                    message: e.to_string(),
                },
            },
            MessageBody::ListSiteRules => {
                let (version, rules) = self
                    .store
                    .load_site_rules()
                    .unwrap_or_else(|_| (1, adm_store::default_site_rules()));
                MessageBody::SiteRulesList { version, rules }
            }
            MessageBody::ImportSiteRulesJson { json } => {
                match serde_json::from_str::<Vec<SiteRule>>(&json) {
                    Ok(rules) => match self.store.save_site_rules(&rules) {
                        Ok(version) => {
                            let event = MessageBody::SiteRulesList {
                                version,
                                rules: rules.clone(),
                            };
                            let _ = self
                                .events_tx
                                .send(Envelope::request(self.next_seq(), event.clone()));
                            self.broadcast_config_updated().await;
                            event
                        }
                        Err(e) => MessageBody::Error {
                            code: "site_rules_save_failed".into(),
                            message: e.to_string(),
                        },
                    },
                    Err(e) => MessageBody::Error {
                        code: "invalid_site_rules_json".into(),
                        message: format!("invalid SiteRule JSON array: {e}"),
                    },
                }
            }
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
                let settings = self
                    .set_global_speed_limiter(enabled, limit_kbps)
                    .await
                    .redacted();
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
            MessageBody::FocusGui => {
                let _ = self
                    .events_tx
                    .send(Envelope::request(self.next_seq(), MessageBody::FocusGui));
                MessageBody::Ack {
                    ok: true,
                    message: Some("focus requested".into()),
                }
            }
            MessageBody::GetDiagnostics => MessageBody::DiagnosticsReport {
                report: self.collect_diagnostics().await,
            },
            MessageBody::InstallNativeHost {
                browser,
                extension_id,
            } => match self.install_native_hosts(&browser, extension_id).await {
                Ok(report) => MessageBody::DiagnosticsReport { report },
                Err(message) => MessageBody::Error {
                    code: "install_native_host_failed".into(),
                    message,
                },
            },
            MessageBody::UninstallNativeHost { browser } => {
                match self.uninstall_native_hosts(&browser).await {
                    Ok(report) => MessageBody::DiagnosticsReport { report },
                    Err(message) => MessageBody::Error {
                        code: "uninstall_native_host_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::SetAutostart { enabled } => match self.set_autostart_enabled(enabled).await {
                Ok(report) => MessageBody::DiagnosticsReport { report },
                Err(message) => MessageBody::Error {
                    code: "set_autostart_failed".into(),
                    message,
                },
            },
            other => MessageBody::Error {
                code: "unexpected_message".into(),
                message: format!("daemon cannot handle client message: {other:?}"),
            },
        }
    }
}
