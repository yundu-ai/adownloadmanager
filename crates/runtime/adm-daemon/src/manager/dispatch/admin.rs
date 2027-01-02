use adm_ipc::{Envelope, MessageBody, RemuxBackendPreference, SiteRule};
use adm_media::RemuxBackend;

use crate::manager::DownloadManager;

fn to_remux_backend(pref: RemuxBackendPreference) -> RemuxBackend {
    match pref {
        RemuxBackendPreference::Auto => RemuxBackend::Auto,
        RemuxBackendPreference::Native => RemuxBackend::NativePureRust,
        RemuxBackendPreference::Ffmpeg => RemuxBackend::FfmpegCopy,
    }
}

impl DownloadManager {
    pub(crate) async fn handle_probe_media(
        &self,
        manifest_url: String,
        headers: std::collections::HashMap<String, String>,
        page_title: Option<String>,
    ) -> MessageBody {
        match self
            .probe_media_manifest(&manifest_url, &headers, page_title.as_deref())
            .await
        {
            Ok(result) => MessageBody::MediaProbeResult { result },
            Err(message) => MessageBody::Error {
                code: "probe_media_failed".into(),
                message,
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn handle_download_media(
        &self,
        manifest_url: String,
        filename: Option<String>,
        headers: std::collections::HashMap<String, String>,
        remux_backend: RemuxBackendPreference,
        selection: Option<adm_ipc::MediaSelectionDto>,
        proxy_override: Option<String>,
        save_dir: Option<String>,
        queue_id: Option<String>,
        start_now: Option<bool>,
        completion_action: Option<adm_ipc::TaskCompletionAction>,
    ) -> MessageBody {
        let raw_name = filename.unwrap_or_default();
        let backend = to_remux_backend(remux_backend);
        let params = crate::manager::spawn_media::MediaDownloadParams {
            manifest_url,
            filename: raw_name,
            headers,
            backend,
            speed_limit_bps: None,
            category_override: None,
            save_dir_override: save_dir
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(std::path::PathBuf::from),
            queue_id: queue_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            start_paused: !start_now.unwrap_or(true),
            expected_checksum: None,
            selection,
            proxy_override: proxy_override
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            completion_action,
        };
        match self.check_duplicate_media_and_handle(params).await {
            Ok(decision) => decision,
            Err(params) => {
                let task_id = self.spawn_media_download_params(params).await;
                if !self.settings().await.silent_download_mode && self.gui_client_count() == 0 {
                    let _ = self.platform.launch_gui();
                }
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(task_id),
                    reason: None,
                    offer_id: None,
                    pending_confirmation: false,
                }
            }
        }
    }

    pub(crate) async fn exclude_media_panel_domain(&self, domain: &str) -> Result<String, String> {
        let normalized = domain.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return Err("domain must not be empty".to_string());
        }
        let mut settings = self.settings.write().await;
        let exists = settings
            .media_panel
            .excluded_domains
            .iter()
            .any(|d| d.trim().eq_ignore_ascii_case(&normalized));
        if !exists {
            settings.media_panel.excluded_domains.push(normalized.clone());
            self.store
                .save_settings(&settings)
                .map_err(|e| e.to_string())?;
        }
        Ok(normalized)
    }

    pub(crate) async fn broadcast_config_updated(&self) {
        let cfg = self.settings().await;
        let (_, site_rules) = self
            .store
            .load_site_rules()
            .unwrap_or_else(|_| (1, adm_store::default_site_rules()));
        let capture_rules = self.compile_active_capture_rules(&site_rules);
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::ConfigUpdated {
                capture_extensions: cfg.capture_extensions,
                excluded_domains: cfg.excluded_domains,
                site_rules,
                capture_rules,
                media_auto_best_quality: cfg.media_auto_best_quality,
                force_capture_hotkey: cfg.force_capture_hotkey,
                bypass_capture_hotkey: cfg.bypass_capture_hotkey,
                media_panel: cfg.media_panel,
                subtitle_preferences: cfg.subtitle_preferences,
            },
        ));
    }

    pub(crate) async fn handle_admin_message(&self, body: MessageBody) -> MessageBody {
        match body {
            MessageBody::PreviewRemoteZip {
                url,
                headers,
                proxy_override,
            } => {
                self.handle_preview_remote_zip(url, headers, proxy_override)
                    .await
            }
            MessageBody::ClearCompletedTasks { delete_files } => {
                let removed = self.clear_completed_tasks(delete_files).await;
                MessageBody::Ack {
                    ok: true,
                    message: Some(format!("cleared {removed} completed tasks")),
                }
            }
            MessageBody::BatchChangeSaveDir {
                task_ids,
                target_dir,
            } => {
                let remembered_dir = target_dir.clone();
                match self.batch_change_save_dir(task_ids, target_dir).await {
                    Ok(moved) => {
                        self.remember_download_dir(&remembered_dir).await;
                        MessageBody::Ack {
                            ok: true,
                            message: Some(format!("moved {moved} tasks")),
                        }
                    }
                    Err(message) => MessageBody::Error {
                        code: "batch_change_save_dir_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::ExportTasks {
                format,
                task_ids,
                queue_id,
            } => self.handle_export_tasks(format, task_ids, queue_id).await,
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
            MessageBody::CreateQueue {
                name,
                max_concurrent,
                queue_type,
                sync_interval_mins,
            } => match self
                .create_queue(name, max_concurrent, queue_type, sync_interval_mins)
                .await
            {
                Ok(queues) => MessageBody::QueueList { queues },
                Err(message) => MessageBody::Error {
                    code: "queue_create_failed".into(),
                    message,
                },
            },
            MessageBody::ConfigureQueue {
                queue_id,
                name,
                queue_type,
                max_concurrent,
                sync_interval_mins,
                retry_interval_secs,
                max_retries,
                schedule,
                completion_action,
                completion_command,
                force_shutdown,
            } => match self
                .configure_queue(crate::manager::scheduler::ConfigureQueueInput {
                    queue_id,
                    name,
                    queue_type,
                    max_concurrent,
                    sync_interval_mins,
                    retry_interval_secs,
                    max_retries,
                    schedule,
                    completion_action,
                    completion_command,
                    force_shutdown,
                })
                .await
            {
                Ok(queues) => MessageBody::QueueList { queues },
                Err(message) => MessageBody::Error {
                    code: "queue_configure_failed".into(),
                    message,
                },
            },
            MessageBody::TriggerSyncQueue { queue_id } => {
                match self.sync_queue_now(&queue_id).await {
                    Ok(count) => MessageBody::Ack {
                        ok: true,
                        message: Some(format!("sync completed ({count} task(s) queued for update)")),
                    },
                    Err(message) => MessageBody::Error {
                        code: "sync_queue_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::DeleteQueue { queue_id } => match self.delete_queue(&queue_id).await {
                Ok(queues) => MessageBody::QueueList { queues },
                Err(message) => MessageBody::Error {
                    code: "queue_delete_failed".into(),
                    message,
                },
            },
            MessageBody::ReorderQueueTasks { queue_id, task_ids } => {
                match self.reorder_queue_tasks(&queue_id, &task_ids).await {
                    Ok(()) => MessageBody::Ack {
                        ok: true,
                        message: Some("queue order updated".into()),
                    },
                    Err(message) => MessageBody::Error {
                        code: "queue_reorder_failed".into(),
                        message,
                    },
                }
            }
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
            MessageBody::CancelPowerAction { countdown_id } => {
                let ok = self.cancel_power_action(&countdown_id);
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "power action cancelled".into()
                    } else {
                        "countdown not found".into()
                    }),
                }
            }
            MessageBody::GetSettings => {
                let settings = self.settings().await.redacted();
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
            MessageBody::TestProxyRoute { url } => self.handle_test_proxy_route(url).await,
            MessageBody::ExcludeMediaPanelDomain { domain } => {
                match self.exclude_media_panel_domain(&domain).await {
                    Ok(normalized) => {
                        let current = self.settings().await.redacted();
                        let resolved_proxy = self.resolved_proxy_label().await;
                        let event = MessageBody::SettingsUpdated {
                            settings: current,
                            resolved_proxy,
                        };
                        let _ = self
                            .events_tx
                            .send(Envelope::request(self.next_seq(), event));
                        self.broadcast_config_updated().await;
                        MessageBody::Ack {
                            ok: true,
                            message: Some(format!("excluded media panel domain: {normalized}")),
                        }
                    }
                    Err(message) => MessageBody::Error {
                        code: "exclude_media_panel_domain_failed".into(),
                        message,
                    },
                }
            }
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
            MessageBody::UpsertCategory { category } => {
                let remembered_dir = category.save_dir.clone();
                match self.upsert_category(category) {
                    Ok(categories) => {
                        self.remember_download_dir(&remembered_dir).await;
                        MessageBody::CategoryList { categories }
                    }
                    Err(message) => MessageBody::Error {
                        code: "category_upsert_failed".into(),
                        message,
                    },
                }
            }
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
            MessageBody::GetQuotaStatus => self.quota_status_message().await,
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
            msg @ (MessageBody::ListGrabberProjects
            | MessageBody::SaveGrabberProject { .. }
            | MessageBody::DeleteGrabberProject { .. }
            | MessageBody::StartGrabberProject { .. }
            | MessageBody::StopGrabberProject { .. }
            | MessageBody::EnqueueGrabberResources { .. }
            | MessageBody::ListGrabberTemplates
            | MessageBody::SaveGrabberTemplate { .. }
            | MessageBody::DeleteGrabberTemplate { .. }
            | MessageBody::SyncGrabberCookie { .. }
            | MessageBody::FinalizeGrabberMirror { .. }) => self.handle_grabber_message(msg).await,
            MessageBody::ListExternalTools => MessageBody::ExternalToolsList {
                tools: self.list_external_tools().await,
            },
            MessageBody::InstallExternalTool(req) => self.handle_install_external_tool(req).await,
            MessageBody::SetExternalToolPath(req) => self.handle_set_external_tool_path(req).await,
            other => self.handle_plugin_message(other).await,
        }
    }
}
