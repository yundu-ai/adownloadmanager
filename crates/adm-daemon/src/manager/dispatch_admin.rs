use adm_ipc::{Envelope, MessageBody};

use super::DownloadManager;

impl DownloadManager {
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
