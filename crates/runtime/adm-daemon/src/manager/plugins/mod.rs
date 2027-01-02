mod extensions;

use adm_ipc::{
    CaptureEnrichRequestDto, CaptureRuleDto, Envelope, MessageBody, PluginActionResultDto,
    PluginAfterDownloadRequestDto, PluginBeforeDownloadRequestDto, PluginResolveUrlRequestDto,
    PluginResolveUrlResponseDto, PluginSummaryDto, PluginsListPayload, SiteRule,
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

pub(crate) fn sanitize_subdirectory(raw: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for part in raw.split(['/', '\\']) {
        let clean = part.trim().trim_matches('.');
        if !clean.is_empty() && clean != ".." {
            out.push(super::offers::sanitize_task_filename(clean));
        }
    }
    out
}

/// Remove ADM-reserved internal control/metadata headers so they never leak to external servers.
pub(crate) fn strip_internal_adm_headers(headers: &mut HashMap<String, String>) {
    headers.retain(|k, _| {
        !matches!(
            k.to_ascii_lowercase().as_str(),
            "x-adm-save-dir"
                | "x-adm-category"
                | "x-adm-subdirectory"
                | "x-adm-metadata"
                | "x-adm-publish-draft-on-complete"
        )
    });
}

/// Normalize plugin enrichment inputs for an incoming `OfferDownload` while stripping reserved headers.
pub(crate) fn normalize_offer_enrichment(
    headers: &mut HashMap<String, String>,
    category: Option<&str>,
    subdirectory: Option<&str>,
) -> (Option<String>, Option<PathBuf>) {
    strip_internal_adm_headers(headers);
    let cat = category
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let sub = subdirectory
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sanitize_subdirectory)
        .filter(|p| !p.as_os_str().is_empty());
    (cat, sub)
}

impl DownloadManager {
    pub fn plugin_registry(&self) -> Arc<PluginRegistry> {
        self.plugins.clone()
    }

    pub fn compile_active_capture_rules(
        &self,
        legacy_site_rules: &[SiteRule],
    ) -> Vec<CaptureRuleDto> {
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

    async fn finish_plugin_action(
        &self,
        plugin_id: Option<String>,
        result: adm_plugin::Result<PluginSummaryDto>,
        broadcast_config: bool,
    ) -> MessageBody {
        match result {
            Ok(summary) => {
                self.broadcast_plugins_updated();
                if broadcast_config {
                    self.broadcast_config_updated().await;
                }
                MessageBody::PluginActionResult(PluginActionResultDto {
                    ok: true,
                    plugin_id: Some(summary.id.clone()),
                    message: None,
                    validation_errors: Vec::new(),
                    plugin: Some(summary),
                })
            }
            Err(err) => error_to_action_result(plugin_id, err),
        }
    }

    pub(crate) async fn handle_plugin_message(&self, body: MessageBody) -> MessageBody {
        match body {
            MessageBody::ListPlugins => MessageBody::PluginsList(PluginsListPayload {
                version: self.plugins.version(),
                plugins: self.plugins.list_summaries(),
            }),
            MessageBody::SetPluginEnabled(req) => {
                let res = self.plugins.set_enabled(&req.plugin_id, req.enabled);
                self.finish_plugin_action(Some(req.plugin_id), res, true)
                    .await
            }
            MessageBody::ApprovePluginPermissions(req) => {
                let res = self.plugins.approve_permissions(&req.plugin_id);
                self.finish_plugin_action(Some(req.plugin_id), res, true)
                    .await
            }
            MessageBody::RevokePluginPermissions(req) => {
                let res = self.plugins.revoke_permissions(&req.plugin_id);
                self.finish_plugin_action(Some(req.plugin_id), res, true)
                    .await
            }
            MessageBody::UpdatePluginSettings(req) => {
                let res = self.plugins.update_settings(&req.plugin_id, req.settings);
                self.finish_plugin_action(Some(req.plugin_id), res, false)
                    .await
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
                let res = self.plugins.import_package(&path, req.overwrite);
                self.finish_plugin_action(None, res, true).await
            }
            MessageBody::EnrichCapture(req) => self.handle_enrich_capture(req).await,
            MessageBody::ResolveUrlWithPlugins(req) => {
                self.handle_resolve_url_with_plugins(req).await
            }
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

    /// Attempt to resolve a user-submitted page URL through active `resolve_url` plugins.
    /// Returns `Some` only when a plugin resolves a distinct non-empty target download URL.
    pub(crate) async fn try_resolve_url_for_download(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
    ) -> Option<PluginResolveUrlResponseDto> {
        let host = extract_host_from_url(url);
        if host.is_empty() {
            return None;
        }
        let req = PluginResolveUrlRequestDto {
            url: url.to_string(),
            host,
            headers: headers.clone(),
        };
        let registry = self.plugins.clone();
        let result = tokio::task::spawn_blocking(move || registry.resolve_url(&req))
            .await
            .ok()?;
        let resolved = result.resolved?;
        let target = resolved.download_url.trim();
        if target.is_empty() {
            return None;
        }
        Some(resolved)
    }

    /// Resolve a `DirectDownloadInput` URL via active `resolve_url` plugins, updating URL/headers/filename
    /// and returning optional `(category_override, save_dir_override)` incorporating plugin subdirectory.
    pub(crate) async fn apply_resolve_url_to_direct_input(
        &self,
        input: &mut super::duplicates::DirectDownloadInput,
    ) -> (Option<String>, Option<PathBuf>) {
        let mut category_override = None;
        let mut resolved_subdir = None;
        if let Some(resolved) = self
            .try_resolve_url_for_download(&input.url, &input.headers)
            .await
        {
            input.url = resolved.download_url;
            for (k, v) in resolved.headers {
                input.headers.entry(k).or_insert(v);
            }
            if input
                .filename
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none()
            {
                input.filename = resolved.filename;
            }
            category_override = resolved.category.filter(|s| !s.trim().is_empty());
            resolved_subdir = resolved
                .subdirectory
                .filter(|s| !s.trim().is_empty())
                .map(|s| sanitize_subdirectory(&s))
                .filter(|p| !p.as_os_str().is_empty());
        }
        let mut save_dir = input
            .save_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        if let Some(sub) = resolved_subdir {
            let fname = input
                .filename
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| super::infer_name_from_url(&input.url));
            let base = if let Some(explicit_dir) = save_dir {
                explicit_dir
            } else {
                self.resolve_category_and_dir_with_overrides(
                    &input.url,
                    &fname,
                    "file",
                    category_override.clone(),
                    None,
                )
                .await
                .1
            };
            save_dir = Some(base.join(sub));
        }
        (category_override, save_dir)
    }

    pub(crate) async fn resolve_offer_category_and_dir(
        &self,
        url: &str,
        filename: &str,
        task_kind: &str,
        category_override: Option<String>,
        save_dir_override: Option<PathBuf>,
        subdirectory: Option<PathBuf>,
    ) -> (String, PathBuf) {
        let (category, base_dir) = self
            .resolve_category_and_dir_with_overrides(
                url,
                filename,
                task_kind,
                category_override,
                save_dir_override,
            )
            .await;
        let dir = match subdirectory {
            Some(sub) => base_dir.join(sub),
            None => base_dir,
        };
        (category, dir)
    }

    /// Execute `before_download` plugins before queueing/starting transfer.
    /// Returns an optional sanitized relative subdirectory to append under the resolved category dir.
    pub(crate) async fn apply_before_download_plugins(
        &self,
        task_id: &str,
        url: &str,
        filename: &mut String,
        headers: &mut HashMap<String, String>,
        category_override: &mut Option<String>,
    ) -> Option<PathBuf> {
        let host = extract_host_from_url(url);
        if host.is_empty() {
            return None;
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
        out.subdirectory
            .filter(|s| !s.trim().is_empty())
            .map(|s| sanitize_subdirectory(&s))
            .filter(|p| !p.as_os_str().is_empty())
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
