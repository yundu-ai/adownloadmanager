pub mod builtins;
pub mod comm;
pub mod discovery;
pub mod error;
pub mod host;
pub mod lifecycle;
pub mod manifest;
pub mod permissions;
pub mod pipeline;
pub mod pipeline_extensions;
mod registry_ext;
pub mod runtime;
pub mod schema;
pub mod storage;
pub mod supply_chain;
pub mod tooling;

use adm_ipc::{
    CaptureEnrichRequestDto, CaptureEnrichResponseDto, CaptureRuleDto,
    PluginAfterDownloadRequestDto, PluginAfterDownloadResponseDto, PluginBeforeDownloadRequestDto,
    PluginBeforeDownloadResponseDto, PluginCapability, PluginResolveUrlRequestDto,
    PluginResolveUrlResultDto, PluginRuntimeKind, PluginStatus, PluginSummaryDto, SiteRule,
};
use adm_platform::tools::ExternalToolRunner;
use adm_store::{StoredPluginState, TaskStore};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use discovery::{discover_plugins, import_plugin_package, EntryPayload};
use manifest::permissions_hash;
use permissions::evaluate_plugin_status;
use pipeline::{
    run_after_download_pipeline, run_before_download_pipeline, run_capture_enrich_pipeline,
    run_resolve_url_pipeline, PipelineContext, PipelineDiagnostic, ResolvedPluginRecord,
};
use runtime::unsupported_capability_error;
use schema::{merge_settings_defaults, validate_settings_value};

pub use error::{PluginError, Result};
pub use manifest::{matches_host_pattern, PluginManifest};
pub use schema::{HookSchemaKind, SchemaSuite};

/// Stateful plugin registry owned by `adm-daemon` handling dual-source discovery,
/// Draft 2020-12 schema validation, permission approval, settings persistence,
/// Capture Rule compilation, and sandboxed JS + Wasm (WIT) hook execution.
pub struct PluginRegistry {
    pub(crate) data_dir: RwLock<PathBuf>,
    store: TaskStore,
    records: RwLock<Vec<ResolvedPluginRecord>>,
    version: AtomicU64,
    tool_runner: RwLock<Option<Arc<dyn ExternalToolRunner>>>,
    pub(crate) services: comm::ServiceRegistry,
    pub(crate) event_bus: comm::PluginEventBus,
}

impl PluginRegistry {
    pub fn new(
        data_dir: PathBuf,
        store: TaskStore,
        tool_runner: Option<Arc<dyn ExternalToolRunner>>,
    ) -> Self {
        let registry = Self {
            data_dir: RwLock::new(data_dir),
            store,
            records: RwLock::new(Vec::new()),
            version: AtomicU64::new(1),
            tool_runner: RwLock::new(tool_runner),
            services: comm::ServiceRegistry::new(),
            event_bus: comm::PluginEventBus::new(),
        };
        let _ = registry.reload();
        registry
    }

    pub fn set_data_dir(&self, dir: PathBuf) {
        if let Ok(mut guard) = self.data_dir.write() {
            *guard = dir;
        }
        let _ = self.reload();
    }

    pub fn set_tool_runner(&self, runner: Arc<dyn ExternalToolRunner>) {
        if let Ok(mut guard) = self.tool_runner.write() {
            *guard = Some(runner);
        }
    }

    pub fn plugins_dir(&self) -> PathBuf {
        self.data_dir
            .read()
            .map(|d| d.join("plugins"))
            .unwrap_or_else(|_| PathBuf::from("plugins"))
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    /// Re-scan built-in and `<data_dir>/plugins/<id>/` packages and reconcile stored states.
    pub fn reload(&self) -> Result<(u64, Vec<PluginSummaryDto>)> {
        let stored_map: HashMap<String, StoredPluginState> = self
            .store
            .list_plugin_states()?
            .into_iter()
            .map(|s| (s.plugin_id.clone(), s))
            .collect();

        let packages = discover_plugins(&self.plugins_dir());
        let mut resolved = Vec::with_capacity(packages.len());

        for mut pkg in packages {
            let stored = stored_map.get(&pkg.id);

            // Validate Wasm Component eagerly on load so malformed binaries surface as `Invalid`.
            if pkg.load_error.is_none() {
                if let EntryPayload::WasmBytes(ref bytes) = pkg.entry_payload {
                    if let Err(err) = runtime::wasm::validate_wasm_component(bytes) {
                        pkg.load_error = Some(err.to_string());
                    }
                }
            }

            if let Some(load_err) = &pkg.load_error {
                resolved.push(ResolvedPluginRecord {
                    status: PluginStatus::Invalid,
                    enabled: false,
                    needs_approval: false,
                    approved_permissions: None,
                    effective_settings: Value::Object(serde_json::Map::new()),
                    last_diagnostic: Some(load_err.clone()),
                    package: pkg,
                });
                continue;
            }

            let manifest = pkg.manifest.as_ref().expect("valid package has manifest");
            let (status, enabled, needs_approval, approved_permissions) =
                evaluate_plugin_status(pkg.source, &manifest.permissions, stored);

            let saved_settings: Value = stored
                .and_then(|s| serde_json::from_str(&s.settings_json).ok())
                .filter(|v: &Value| v.is_object())
                .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
            let effective_settings =
                merge_settings_defaults(manifest.settings_schema.as_ref(), &saved_settings);

            resolved.push(ResolvedPluginRecord {
                package: pkg,
                status,
                enabled,
                needs_approval,
                approved_permissions,
                effective_settings,
                last_diagnostic: stored.and_then(|s| s.last_diagnostic.clone()),
            });
        }

        if let Ok(mut guard) = self.records.write() {
            *guard = resolved;
        }
        // Apply SemVer dependency resolution to surface missing/incompatible dependencies.
        let dep_report = self.resolve_plugin_dependencies();
        if let Ok(mut guard) = self.records.write() {
            for rec in guard.iter_mut() {
                if let Some(outcome) = dep_report.outcomes.get(&rec.package.id)
                    && let Some(reason) = outcome.error_reason()
                    && rec.status != PluginStatus::Invalid
                {
                    rec.status = PluginStatus::DependencyError;
                    rec.enabled = false;
                    rec.last_diagnostic = Some(reason.to_string());
                }
            }
        }
        self.sync_service_registry();
        let ver = self.version.fetch_add(1, Ordering::Relaxed) + 1;
        Ok((ver, self.list_summaries()))
    }

    pub fn list_summaries(&self) -> Vec<PluginSummaryDto> {
        self.records
            .read()
            .map(|list| list.iter().map(to_summary_dto).collect())
            .unwrap_or_default()
    }

    pub fn get_summary(&self, plugin_id: &str) -> Option<PluginSummaryDto> {
        self.records.read().ok().and_then(|list| {
            list.iter()
                .find(|r| r.package.id == plugin_id)
                .map(to_summary_dto)
        })
    }

    /// Compile all active plugins' `CaptureRuleDto` entries merged with legacy `SiteRule` entries.
    pub fn compile_capture_rules(&self, legacy_site_rules: &[SiteRule]) -> Vec<CaptureRuleDto> {
        let mut rules = Vec::new();
        if let Ok(guard) = self.records.read() {
            for rec in guard.iter() {
                if rec.status != PluginStatus::Active || !rec.enabled {
                    continue;
                }
                if let Some(manifest) = &rec.package.manifest {
                    if let Some(rule) = manifest.to_capture_rule(true) {
                        rules.push(rule);
                    }
                }
            }
        }
        for legacy in legacy_site_rules {
            if legacy.enabled {
                rules.push(CaptureRuleDto::from_legacy_site_rule(legacy));
            }
        }
        rules.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
        rules
    }

    pub fn set_enabled(&self, plugin_id: &str, enabled: bool) -> Result<PluginSummaryDto> {
        let record = self.find_record(plugin_id)?;
        if record.status == PluginStatus::Invalid {
            return Err(PluginError::InvalidPackage(
                record
                    .last_diagnostic
                    .unwrap_or_else(|| "Plugin manifest is invalid".to_string()),
            ));
        }
        if enabled && record.needs_approval {
            return Err(PluginError::PermissionDenied(format!(
                "Plugin '{plugin_id}' requires explicit permission approval before enabling"
            )));
        }
        let mut stored = self.load_or_default_stored(plugin_id);
        stored.enabled = enabled;
        stored.updated_at = 0;
        self.store.upsert_plugin_state(&stored)?;
        let _ = self.reload()?;
        self.get_summary(plugin_id)
            .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))
    }

    pub fn approve_permissions(&self, plugin_id: &str) -> Result<PluginSummaryDto> {
        let record = self.find_record(plugin_id)?;
        let manifest = record.package.manifest.ok_or_else(|| {
            PluginError::InvalidPackage("Cannot approve permissions for invalid plugin".to_string())
        })?;
        let normalized = manifest.permissions.normalized();
        let hash = permissions_hash(&normalized);
        let json = serde_json::to_string(&normalized)?;
        let mut stored = self.load_or_default_stored(plugin_id);
        stored.approved_permissions_hash = Some(hash);
        stored.approved_permissions_json = json;
        stored.enabled = true;
        stored.updated_at = 0;
        self.store.upsert_plugin_state(&stored)?;
        let _ = self.reload()?;
        self.get_summary(plugin_id)
            .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))
    }

    pub fn revoke_permissions(&self, plugin_id: &str) -> Result<PluginSummaryDto> {
        let _ = self.find_record(plugin_id)?;
        let mut stored = self.load_or_default_stored(plugin_id);
        stored.approved_permissions_hash = None;
        stored.approved_permissions_json = "{}".to_string();
        stored.enabled = false;
        stored.updated_at = 0;
        self.store.upsert_plugin_state(&stored)?;
        let _ = self.reload()?;
        self.get_summary(plugin_id)
            .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))
    }

    pub fn update_settings(&self, plugin_id: &str, settings: Value) -> Result<PluginSummaryDto> {
        let record = self.find_record(plugin_id)?;
        let manifest = record.package.manifest.ok_or_else(|| {
            PluginError::InvalidPackage("Cannot update settings for invalid plugin".to_string())
        })?;
        let merged = merge_settings_defaults(manifest.settings_schema.as_ref(), &settings);
        validate_settings_value(manifest.settings_schema.as_ref(), &merged)?;
        let mut stored = self.load_or_default_stored(plugin_id);
        stored.settings_json = serde_json::to_string(&merged)?;
        stored.updated_at = 0;
        self.store.upsert_plugin_state(&stored)?;
        let _ = self.reload()?;
        self.get_summary(plugin_id)
            .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))
    }

    pub fn import_package(&self, source_path: &Path, overwrite: bool) -> Result<PluginSummaryDto> {
        let plugin_id = import_plugin_package(source_path, &self.plugins_dir(), overwrite)?;
        let _ = self.reload()?;
        self.get_summary(&plugin_id)
            .ok_or_else(|| PluginError::NotFound(plugin_id))
    }

    pub fn invoke_reserved_capability(
        &self,
        plugin_id: &str,
        capability: PluginCapability,
    ) -> Result<()> {
        let record = self.find_record(plugin_id)?;
        let cap_name = match capability {
            PluginCapability::Publish => "publish",
            PluginCapability::Ui => "ui",
            _ => return Ok(()),
        };
        let err = unsupported_capability_error(&record.package.id, cap_name);
        self.record_diagnostics(&[PipelineDiagnostic {
            plugin_id: record.package.id,
            message: err.to_string(),
        }]);
        Err(err)
    }

    pub fn enrich_capture(&self, req: &CaptureEnrichRequestDto) -> CaptureEnrichResponseDto {
        let snapshot = self.snapshot_records();
        let ctx = self.pipeline_context(Vec::new());
        let (resp, diags) = run_capture_enrich_pipeline(&snapshot, req, &ctx);
        self.record_diagnostics(&diags);
        resp
    }

    pub fn resolve_url(&self, req: &PluginResolveUrlRequestDto) -> PluginResolveUrlResultDto {
        let snapshot = self.snapshot_records();
        let ctx = self.pipeline_context(Vec::new());
        let (resp, diags) = run_resolve_url_pipeline(&snapshot, req, &ctx);
        self.record_diagnostics(&diags);
        resp
    }

    pub fn before_download(
        &self,
        req: &PluginBeforeDownloadRequestDto,
        artifact_dirs: Vec<PathBuf>,
    ) -> PluginBeforeDownloadResponseDto {
        let snapshot = self.snapshot_records();
        let ctx = self.pipeline_context(artifact_dirs);
        let (resp, diags) = run_before_download_pipeline(&snapshot, req, &ctx);
        self.record_diagnostics(&diags);
        resp
    }

    pub fn after_download(
        &self,
        req: &PluginAfterDownloadRequestDto,
        artifact_dirs: Vec<PathBuf>,
    ) -> Vec<PluginAfterDownloadResponseDto> {
        let snapshot = self.snapshot_records();
        let ctx = self.pipeline_context(artifact_dirs);
        let (outputs, diags) = run_after_download_pipeline(&snapshot, req, &ctx);
        self.record_diagnostics(&diags);
        outputs
    }

    pub(crate) fn pipeline_context(&self, artifact_dirs: Vec<PathBuf>) -> PipelineContext {
        let data_root = self
            .data_dir
            .read()
            .map(|d| d.clone())
            .unwrap_or_else(|_| PathBuf::from("."));
        PipelineContext {
            data_root,
            artifact_dirs,
            tool_runner: self.tool_runner.read().ok().and_then(|g| g.clone()),
        }
    }

    pub(crate) fn snapshot_records(&self) -> Vec<ResolvedPluginRecord> {
        self.records
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn find_record(&self, plugin_id: &str) -> Result<ResolvedPluginRecord> {
        self.records
            .read()
            .ok()
            .and_then(|list| list.iter().find(|r| r.package.id == plugin_id).cloned())
            .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))
    }

    fn load_or_default_stored(&self, plugin_id: &str) -> StoredPluginState {
        self.store
            .get_plugin_state(plugin_id)
            .ok()
            .flatten()
            .unwrap_or_else(|| StoredPluginState {
                plugin_id: plugin_id.to_string(),
                enabled: true,
                approved_permissions_hash: None,
                approved_permissions_json: "{}".to_string(),
                settings_json: "{}".to_string(),
                last_diagnostic: None,
                updated_at: 0,
            })
    }

    pub(crate) fn record_diagnostics(&self, diags: &[PipelineDiagnostic]) {
        if diags.is_empty() {
            return;
        }
        for d in diags {
            let _ = self.store.set_plugin_diagnostic(&d.plugin_id, Some(&d.message));
        }
        if let Ok(mut guard) = self.records.write() {
            for d in diags {
                if let Some(rec) = guard.iter_mut().find(|r| r.package.id == d.plugin_id) {
                    rec.last_diagnostic = Some(d.message.clone());
                }
            }
        }
    }
}

fn to_summary_dto(rec: &ResolvedPluginRecord) -> PluginSummaryDto {
    if let Some(m) = &rec.package.manifest {
        PluginSummaryDto {
            id: m.id.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
            description: m.description.clone(),
            author: m.author.clone(),
            homepage: m.homepage.clone(),
            runtime: m.runtime,
            source: rec.package.source,
            status: rec.status,
            enabled: rec.enabled,
            priority: m.priority,
            host_patterns: m.effective_host_patterns(),
            capabilities: m.capabilities.clone(),
            permissions: m.permissions.normalized(),
            approved_permissions: rec.approved_permissions.clone(),
            needs_permission_approval: rec.needs_approval,
            settings_schema: m.settings_schema.clone(),
            settings: match m.settings_schema.as_ref() {
                Some(schema) => {
                    storage::SecretSettingsGuard::redact_secrets(schema, &rec.effective_settings)
                }
                None => rec.effective_settings.clone(),
            },
            last_diagnostic: rec.last_diagnostic.clone(),
            has_capture_rule: m.capture.is_some(),
            license: m.license.clone(),
            wit_version: m.wit_version.clone(),
            trust_tier: match rec.package.source {
                adm_ipc::PluginSourceKind::Builtin => adm_ipc::PluginTrustTier::Builtin,
                _ => adm_ipc::PluginTrustTier::Unverified,
            },
        }
    } else {
        PluginSummaryDto {
            id: rec.package.id.clone(),
            name: rec.package.id.clone(),
            version: "0.0.0".to_string(),
            description: String::new(),
            author: String::new(),
            homepage: None,
            runtime: PluginRuntimeKind::Declarative,
            source: rec.package.source,
            status: PluginStatus::Invalid,
            enabled: false,
            priority: 0,
            host_patterns: Vec::new(),
            capabilities: Vec::new(),
            permissions: Default::default(),
            approved_permissions: None,
            needs_permission_approval: false,
            settings_schema: None,
            settings: Value::Object(serde_json::Map::new()),
            last_diagnostic: rec.last_diagnostic.clone(),
            has_capture_rule: false,
            license: None,
            wit_version: None,
            trust_tier: adm_ipc::PluginTrustTier::Unverified,
        }
    }
}
