use adm_ipc::{
    PluginSubtitleFetchRequestDto, PluginSubtitleFetchResponseDto,
    PluginTransferCanHandleRequestDto, PluginTransferCanHandleResponseDto,
    PluginTransferExecuteRequestDto, PluginTransferExecuteResponseDto, PluginTransferProgressDto,
};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::comm::{PluginEventBus, ServiceProvider, ServiceRegistry};
use crate::lifecycle::{
    resolve_dependencies, DependencyNode, DependencyResolutionReport, DependencySpec,
};
use crate::pipeline_extensions::{
    execute_sidecar_transfer, run_subtitle_fetch_pipeline, run_transfer_can_handle_pipeline,
};
use crate::storage::PluginKvStore;
use crate::{PluginRegistry, Result};

impl PluginRegistry {
    /// Access the OSGi-style service registry synced with active plugins.
    pub fn service_registry(&self) -> &ServiceRegistry {
        &self.services
    }

    /// Access the typed inter-plugin event bus.
    pub fn event_bus(&self) -> &PluginEventBus {
        &self.event_bus
    }

    /// Open the isolated per-plugin KV store under `<data_dir>/plugin_data/<plugin_id>/kv.json`.
    pub fn kv_store(&self, plugin_id: &str) -> Result<PluginKvStore> {
        let data_root = self
            .data_dir
            .read()
            .map(|d| d.clone())
            .unwrap_or_else(|_| std::path::PathBuf::from("."));
        PluginKvStore::new(data_root, plugin_id)
    }

    /// Run SemVer dependency & host-engine resolution across currently loaded plugins.
    pub fn resolve_plugin_dependencies(&self) -> DependencyResolutionReport {
        let snapshot = self.snapshot_records();
        let nodes: Vec<DependencyNode> = snapshot
            .iter()
            .filter_map(|rec| {
                let m = rec.package.manifest.as_ref()?;
                let mut deps: Vec<DependencySpec> = m
                    .dependencies
                    .iter()
                    .map(|(id, req)| DependencySpec {
                        id: id.clone(),
                        version_req: req.clone(),
                        optional: false,
                    })
                    .collect();
                for (id, req) in &m.optional_dependencies {
                    deps.push(DependencySpec {
                        id: id.clone(),
                        version_req: req.clone(),
                        optional: true,
                    });
                }
                Some(DependencyNode {
                    id: m.id.clone(),
                    version: m.version.clone(),
                    engines_adm: m.engines.as_ref().and_then(|e| e.adm.clone()),
                    dependencies: deps,
                })
            })
            .collect();
        resolve_dependencies(&nodes, env!("CARGO_PKG_VERSION"))
    }

    /// Probe active `transfer_executor` plugins in priority order for URL ownership.
    pub fn probe_transfer_executor(
        &self,
        req: &PluginTransferCanHandleRequestDto,
    ) -> Option<(String, PluginTransferCanHandleResponseDto)> {
        let snapshot = self.snapshot_records();
        let ctx = self.pipeline_context(Vec::new());
        let (matched, diags) = run_transfer_can_handle_pipeline(&snapshot, req, &ctx);
        self.record_diagnostics(&diags);
        matched
    }

    /// Execute a managed transfer on a Sidecar `transfer_executor` plugin with streaming progress.
    pub fn execute_sidecar_transfer<F>(
        &self,
        plugin_id: &str,
        req: &PluginTransferExecuteRequestDto,
        cancel_flag: Arc<AtomicBool>,
        on_progress: F,
        timeout_ms: u64,
    ) -> Result<PluginTransferExecuteResponseDto>
    where
        F: FnMut(PluginTransferProgressDto),
    {
        let snapshot = self.snapshot_records();
        execute_sidecar_transfer(&snapshot, plugin_id, req, cancel_flag, on_progress, timeout_ms)
    }

    /// Query active `subtitle_provider` plugins in priority order.
    pub fn fetch_subtitles(
        &self,
        req: &PluginSubtitleFetchRequestDto,
    ) -> Option<(String, PluginSubtitleFetchResponseDto)> {
        let snapshot = self.snapshot_records();
        let ctx = self.pipeline_context(Vec::new());
        let (matched, diags) = run_subtitle_fetch_pipeline(&snapshot, req, &ctx);
        self.record_diagnostics(&diags);
        matched
    }

    pub(crate) fn sync_service_registry(&self) {
        let snapshot = self.snapshot_records();
        for rec in &snapshot {
            self.services.unregister_plugin(&rec.package.id);
        }
        for rec in &snapshot {
            if rec.status != adm_ipc::PluginStatus::Active || !rec.enabled {
                continue;
            }
            let Some(m) = rec.package.manifest.as_ref() else {
                continue;
            };
            let mut eps: Vec<String> = m.provides.clone();
            if eps.is_empty() {
                for cap in &m.capabilities {
                    let name = match cap {
                        adm_ipc::PluginCapability::Capture => "capture.enricher",
                        adm_ipc::PluginCapability::ResolveUrl => "url.resolver",
                        adm_ipc::PluginCapability::DownloadHooks => "transfer.hook",
                        adm_ipc::PluginCapability::TransferExecutor => "transfer.executor",
                        adm_ipc::PluginCapability::SubtitleProvider => "subtitle.provider",
                        adm_ipc::PluginCapability::Publish => "publish.adapter",
                        adm_ipc::PluginCapability::Ui => "ui.panel",
                    };
                    eps.push(name.to_string());
                }
            }
            for ep in eps {
                let _ = self.services.register(ServiceProvider {
                    extension_point: ep,
                    plugin_id: m.id.clone(),
                    priority: m.priority,
                    host_patterns: m.effective_host_patterns(),
                });
            }
        }
    }
}
