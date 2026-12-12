use adm_ipc::{
    CaptureEnrichRequestDto, CaptureRuleDto, Envelope, MessageBody, PluginActionResultDto,
    PluginAfterDownloadRequestDto, PluginBeforeDownloadRequestDto, PluginResolveUrlRequestDto,
    PluginsListPayload, SiteRule,
};
use adm_platform::tools::ExternalToolRunner;
use adm_plugin::{PluginError, PluginRegistry};
use adm_store::TaskStore;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use url::Url;

use super::DownloadManager;

pub(crate) fn init_registry(
    data_dir: PathBuf,
    store: TaskStore,
    tool_runner: Arc<dyn ExternalToolRunner>,
) -> Arc<PluginRegistry> {
    Arc::new(PluginRegistry::new(data_dir, store, Some(tool_runner)))
}

pub(crate) fn extract_host_from_url(raw_url: &str) -> String {
    Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default()
}

impl DownloadManager {
    pub fn plugin_registry(&self) -> &Arc<PluginRegistry> {
        &self.plugins
    }

    pub fn compile_active_capture_rules(&self, legacy_site_rules: &[SiteRule]) -> Vec<CaptureRuleDto> {
        self.plugins.compile_capture_rules(legacy_site_rules)
    }

    pub(crate) fn broadcast_plugins_updated(&self) {
        let payload = PluginsListPayload {
            version: self.plugins.version(),
            plugins: self.plugins.list_summaries(),
        };
        let _ = self
            .events_tx
            .send(Envelope::request(self.next_seq(), MessageBody::PluginsUpdated(payload)));
    }

    pub(crate) async fn handle_plugin_message(&self, body: MessageBody) -> MessageBody {
        match body {
            MessageBody::ListPlugins => MessageBody::PluginsList(PluginsListPayload {
                version: self.plugins.version(),
                plugins: self.plugins.list_summaries(),
            }),
            MessageBody::SetPluginEnabled(req) => {
                match self.plugins.set_enabled(&req.plugin_id, req.enabled) {
                    Ok(summary) => {
                        self.broadcast_plugins_updated();
                        self.broadcast_config_updated().await;
                        MessageBody::PluginActionResult(PluginActionResultDto {
                            ok: true,
                            plugin_id: Some(summary.id.clone()),
                            message: None,
                            validation_errors: Vec::new(),
                            plugin: Some(summary),
                        })
                    }
                    Err(err) => error_to_action_result(Some(req.plugin_id), err),
                }
            }
            MessageBody::ApprovePluginPermissions(req) => {
                match self.plugins.approve_permissions(&req.plugin_id) {
                    Ok(summary) => {
                        self.broadcast_plugins_updated();
                        self.broadcast_config_updated().await;
                        MessageBody::PluginActionResult(PluginActionResultDto {
                            ok: true,
                            plugin_id: Some(summary.id.clone()),
                            message: None,
                            validation_errors: Vec::new(),
                            plugin: Some(summary),
                        })
                    }
                    Err(err) => error_to_action_result(Some(req.plugin_id), err),
                }
            }
            MessageBody::RevokePluginPermissions(req) => {
                match self.plugins.revoke_permissions(&req.plugin_id) {
                    Ok(summary) => {
                        self.broadcast_plugins_updated();
                        self.broadcast_config_updated().await;
                        MessageBody::PluginActionResult(PluginActionResultDto {
                            ok: true,
                            plugin_id: Some(summary.id.clone()),
                            message: None,
                            validation_errors: Vec::new(),
                            plugin: Some(summary),
                        })
                    }
                    Err(err) => error_to_action_result(Some(req.plugin_id), err),
                }
            }
            MessageBody::UpdatePluginSettings(req) => {
                match self.plugins.update_settings(&req.plugin_id, req.settings) {
                    Ok(summary) => {
                        self.broadcast_plugins_updated();
                        MessageBody::PluginActionResult(PluginActionResultDto {
                            ok: true,
                            plugin_id: Some(summary.id.clone()),
                            message: None,
                            validation_errors: Vec::new(),
                            plugin: Some(summary),
                        })
                    }
                    Err(err) => error_to_action_result(Some(req.plugin_id), err),
                }
            }
            MessageBody::ReloadPlugins => match self.plugins.reload() {
                Ok((version, plugins)) => {
                    self.broadcast_plugins_updated();
                    self.broadcast_config_updated().await;
                    MessageBody::PluginsList(PluginsListPayload { version, plugins })
                }
                Err(err) => error_to_action_result(None, err),
            },
            MessageBody::ImportPlugin(req) => {
                let path = PathBuf::from(&req.source_path);
                match self.plugins.import_package(&path, req.overwrite) {
                    Ok(summary) => {
                        self.broadcast_plugins_updated();
                        self.broadcast_config_updated().await;
                        MessageBody::PluginActionResult(PluginActionResultDto {
                            ok: true,
                            plugin_id: Some(summary.id.clone()),
                            message: None,
                            validation_errors: Vec::new(),
                            plugin: Some(summary),
                        })
                    }
                    Err(err) => error_to_action_result(None, err),
                }
            }
            MessageBody::EnrichCapture(req) => self.handle_enrich_capture(req).await,
            MessageBody::ResolveUrlWithPlugins(req) => self.handle_resolve_url_with_plugins(req).await,
            other => self.handle_publish_message(other).await,
        }
    }

    async fn handle_enrich_capture(&self, mut req: CaptureEnrichRequestDto) -> MessageBody {
        if req.host.trim().is_empty() {
            req.host = extract_host_from_url(&req.page_url);
        }
        let registry = self.plugins.clone();
        let resp = tokio::task::spawn_blocking(move || registry.enrich_capture(&req))
            .await
            .unwrap_or_default();
        MessageBody::CaptureEnriched(resp)
    }

    async fn handle_resolve_url_with_plugins(
        &self,
        mut req: PluginResolveUrlRequestDto,
    ) -> MessageBody {
        if req.host.trim().is_empty() {
            req.host = extract_host_from_url(&req.url);
        }
        let registry = self.plugins.clone();
        let resp = tokio::task::spawn_blocking(move || registry.resolve_url(&req))
            .await
            .unwrap_or_default();
        MessageBody::UrlResolved(resp)
    }

    /// Execute `before_download` plugins on a new download before queueing/starting transfer.
    pub(crate) async fn apply_before_download_plugins(
        &self,
        task_id: &str,
        url: &str,
        filename: &mut String,
        headers: &mut HashMap<String, String>,
        category_override: &mut Option<String>,
        save_dir_override: &mut Option<PathBuf>,
    ) {
        let host = extract_host_from_url(url);
        if host.is_empty() {
            return;
        }
        let req = PluginBeforeDownloadRequestDto {
            task_id: task_id.to_string(),
            url: url.to_string(),
            host,
            filename: filename.clone(),
            category: category_override.clone(),
            headers: headers.clone(),
        };
        let registry = self.plugins.clone();
        let out = tokio::task::spawn_blocking(move || registry.before_download(&req, Vec::new()))
            .await
            .unwrap_or_default();

        if let Some(new_name) = out.filename.filter(|s| !s.trim().is_empty()) {
            *filename = super::offers::sanitize_task_filename(&new_name);
        }
        for rm in out.remove_headers {
            headers.retain(|k, _| !k.eq_ignore_ascii_case(&rm));
        }
        for (k, v) in out.headers_patch {
            headers.insert(k, v);
        }
        if category_override.is_none() {
            if let Some(cat) = out.category.filter(|s| !s.trim().is_empty()) {
                *category_override = Some(cat);
            }
        }
        if let Some(subdir) = out.subdirectory.filter(|s| !s.trim().is_empty()) {
            let safe_sub = sanitize_subdirectory(&subdir);
            if !safe_sub.as_os_str().is_empty() {
                let base = save_dir_override.clone().unwrap_or_else(|| {
                    PathBuf::from(&self.settings.try_read().map(|s| s.download_dir.clone()).unwrap_or_default())
                });
                if !base.as_os_str().is_empty() {
                    *save_dir_override = Some(base.join(safe_sub));
                }
            }
        }
    }

    /// Trigger `after_download` plugins asynchronously after a task finishes without ever failing the task.
    pub(crate) fn spawn_after_download_plugins(
        &self,
        task_id: String,
        url: String,
        filename: String,
        output_path: PathBuf,
        category: String,
        total_bytes: Option<u64>,
    ) {
        let host = extract_host_from_url(&url);
        if host.is_empty() {
            return;
        }
        let registry = self.plugins.clone();
        tokio::spawn(async move {
            let req = PluginAfterDownloadRequestDto {
                task_id,
                url,
                host,
                filename,
                output_path: output_path.display().to_string(),
                category: Some(category),
                total_bytes,
            };
            let artifact_dirs = output_path
                .parent()
                .map(|p| vec![p.to_path_buf()])
                .unwrap_or_default();
            let _ = tokio::task::spawn_blocking(move || registry.after_download(&req, artifact_dirs))
                .await;
        });
    }
}

fn sanitize_subdirectory(raw: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for part in raw.split(['/', '\\']) {
        let clean = part.trim().trim_matches('.');
        if !clean.is_empty() && clean != ".." {
            out.push(super::offers::sanitize_task_filename(clean));
        }
    }
    out
}

fn error_to_action_result(plugin_id: Option<String>, err: PluginError) -> MessageBody {
    let (message, validation_errors) = match err {
        PluginError::Validation(errs) => (Some("Schema validation failed".to_string()), errs),
        other => (Some(other.to_string()), Vec::new()),
    };
    MessageBody::PluginActionResult(PluginActionResultDto {
        ok: false,
        plugin_id,
        message,
        validation_errors,
        plugin: None,
    })
}
