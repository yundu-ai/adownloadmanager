use adm_ipc::{
    CaptureEnrichRequestDto, CaptureEnrichResponseDto, PluginAfterDownloadRequestDto,
    PluginAfterDownloadResponseDto, PluginBeforeDownloadRequestDto,
    PluginBeforeDownloadResponseDto, PluginCapability, PluginResolveUrlRequestDto,
    PluginResolveUrlResponseDto, PluginResolveUrlResultDto, PluginRuntimeKind, PluginSourceKind,
    PluginStatus,
};
use adm_platform::tools::ExternalToolRunner;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use crate::discovery::LoadedPluginPackage;
use crate::host::PluginHostBridge;
use crate::manifest::host_pattern_specificity;
use crate::permissions::PermissionGuard;
use crate::runtime::{invoke_hook_with_timeout, HookKind};
use crate::schema::SchemaSuite;

const CAPTURE_ENRICH_TOTAL_BUDGET_MS: u64 = 1_200;

#[derive(Debug, Clone)]
pub struct ResolvedPluginRecord {
    pub package: LoadedPluginPackage,
    pub status: PluginStatus,
    pub enabled: bool,
    pub needs_approval: bool,
    pub approved_permissions: Option<adm_ipc::PluginPermissionsDto>,
    pub effective_settings: Value,
    pub last_diagnostic: Option<String>,
}

/// Deterministic pipeline priority key matching spec order:
/// `UserOverride` > explicit `priority` > domain specificity (`exact` > `*.sub` > `*`) >
/// third-party `User` over `Builtin` (tie-breaker) > plugin ID lexicographical order.
pub fn rank_candidates<'a>(
    records: &'a [ResolvedPluginRecord],
    host: &str,
    required_capability: PluginCapability,
) -> Vec<&'a ResolvedPluginRecord> {
    let mut matched: Vec<(u8, i32, u8, u8, &str, &'a ResolvedPluginRecord)> = Vec::new();
    for rec in records {
        if rec.status != PluginStatus::Active || !rec.enabled {
            continue;
        }
        let Some(manifest) = rec.package.manifest.as_ref() else {
            continue;
        };
        if manifest.runtime == PluginRuntimeKind::Declarative {
            continue;
        }
        if !manifest.has_capability(required_capability) {
            continue;
        }
        let patterns = manifest.effective_host_patterns();
        let specificity = if patterns.is_empty() {
            1
        } else {
            host_pattern_specificity(host, &patterns)
        };
        if specificity == 0 {
            continue;
        }
        let override_tier = u8::from(rec.package.source == PluginSourceKind::UserOverride);
        let user_tier = u8::from(rec.package.source != PluginSourceKind::Builtin);
        matched.push((
            override_tier,
            manifest.priority,
            specificity,
            user_tier,
            &rec.package.id,
            rec,
        ));
    }

    matched.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| a.4.cmp(b.4))
    });
    matched.into_iter().map(|entry| entry.5).collect()
}

#[derive(Clone)]
pub struct PipelineContext {
    pub data_root: PathBuf,
    pub artifact_dirs: Vec<PathBuf>,
    pub tool_runner: Option<Arc<dyn ExternalToolRunner>>,
}

impl PipelineContext {
    pub(crate) fn build_bridge(&self, rec: &ResolvedPluginRecord) -> PluginHostBridge {
        let granted = if rec.package.source == PluginSourceKind::Builtin {
            rec.package
                .manifest
                .as_ref()
                .map(|m| m.permissions.normalized())
                .unwrap_or_default()
        } else {
            rec.approved_permissions.clone().unwrap_or_default()
        };
        let guard = PermissionGuard {
            plugin_id: rec.package.id.clone(),
            granted,
            data_root: self.data_root.clone(),
            plugin_data_dir: self.data_root.join("plugin_data").join(&rec.package.id),
            allowed_artifact_dirs: self.artifact_dirs.clone(),
        };
        PluginHostBridge::new(
            rec.effective_settings.clone(),
            guard,
            self.tool_runner.clone(),
        )
    }
}

pub struct PipelineDiagnostic {
    pub plugin_id: String,
    pub message: String,
}

fn invoke_and_validate_hook<T: DeserializeOwned>(
    rec: &ResolvedPluginRecord,
    hook: HookKind,
    req_val: &Value,
    ctx: &PipelineContext,
    timeout_ms: u64,
    diagnostics: &mut Vec<PipelineDiagnostic>,
    public_diagnostics: Option<&mut Vec<String>>,
) -> Option<T> {
    let bridge = ctx.build_bridge(rec);
    let label = hook.js_fn_name();
    match invoke_hook_with_timeout(&rec.package.entry_payload, hook, req_val, bridge, timeout_ms) {
        Ok(Some(raw)) => {
            if let Err(err) = SchemaSuite::global().validate_hook(hook.response_schema(), &raw) {
                record_hook_diag(
                    &rec.package.id,
                    format!("plugin '{}' {label} output schema invalid: {err}", rec.package.id),
                    diagnostics,
                    public_diagnostics,
                );
                return None;
            }
            match serde_json::from_value::<T>(raw) {
                Ok(parsed) => Some(parsed),
                Err(e) => {
                    record_hook_diag(
                        &rec.package.id,
                        format!("plugin '{}' {label} output parse failed: {e}", rec.package.id),
                        diagnostics,
                        public_diagnostics,
                    );
                    None
                }
            }
        }
        Ok(None) => None,
        Err(err) => {
            record_hook_diag(
                &rec.package.id,
                format!("plugin '{}' {label} failed: {err}", rec.package.id),
                diagnostics,
                public_diagnostics,
            );
            None
        }
    }
}

fn record_hook_diag(
    plugin_id: &str,
    msg: String,
    diagnostics: &mut Vec<PipelineDiagnostic>,
    public_diagnostics: Option<&mut Vec<String>>,
) {
    if let Some(pub_diags) = public_diagnostics {
        pub_diags.push(msg.clone());
    }
    diagnostics.push(PipelineDiagnostic {
        plugin_id: plugin_id.to_string(),
        message: msg,
    });
}

/// Run `on_capture_enrich` across matching active plugins within a strict total latency budget.
/// Single-value decisions use first non-empty winner; accumulative fields merge in priority order.
pub fn run_capture_enrich_pipeline(
    records: &[ResolvedPluginRecord],
    req: &CaptureEnrichRequestDto,
    ctx: &PipelineContext,
) -> (CaptureEnrichResponseDto, Vec<PipelineDiagnostic>) {
    let mut aggregate = CaptureEnrichResponseDto::default();
    let mut diagnostics = Vec::new();
    let mut tag_set = BTreeSet::new();

    let req_val = match serde_json::to_value(req) {
        Ok(v) => v,
        Err(e) => {
            aggregate
                .diagnostics
                .push(format!("request serialize error: {e}"));
            return (aggregate, diagnostics);
        }
    };

    let started = Instant::now();
    for rec in rank_candidates(records, &req.host, PluginCapability::Capture) {
        let elapsed = started.elapsed().as_millis() as u64;
        if elapsed >= CAPTURE_ENRICH_TOTAL_BUDGET_MS {
            aggregate.diagnostics.push(format!(
                "capture enrich total budget ({CAPTURE_ENRICH_TOTAL_BUDGET_MS}ms) exhausted before plugin '{}'",
                rec.package.id
            ));
            break;
        }
        let remaining = (CAPTURE_ENRICH_TOTAL_BUDGET_MS - elapsed)
            .min(HookKind::CaptureEnrich.timeout_ms());
        let Some(parsed) = invoke_and_validate_hook::<CaptureEnrichResponseDto>(
            rec,
            HookKind::CaptureEnrich,
            &req_val,
            ctx,
            remaining,
            &mut diagnostics,
            Some(&mut aggregate.diagnostics),
        ) else {
            continue;
        };

        aggregate.matched_plugin_ids.push(rec.package.id.clone());
        if aggregate.filename.is_none() {
            aggregate.filename = parsed.filename.filter(|s| !s.trim().is_empty());
        }
        if aggregate.title.is_none() {
            aggregate.title = parsed.title.filter(|s| !s.trim().is_empty());
        }
        if aggregate.category.is_none() {
            aggregate.category = parsed.category.filter(|s| !s.trim().is_empty());
        }
        if aggregate.subdirectory.is_none() {
            aggregate.subdirectory = parsed.subdirectory.filter(|s| !s.trim().is_empty());
        }
        for tag in parsed.tags {
            let clean = tag.trim().to_string();
            if !clean.is_empty() && tag_set.insert(clean.clone()) {
                aggregate.tags.push(clean);
            }
        }
        for (k, v) in parsed.metadata {
            aggregate.metadata.entry(k).or_insert(v);
        }
        for u in parsed.preferred_media_urls {
            if !aggregate.preferred_media_urls.contains(&u) {
                aggregate.preferred_media_urls.push(u);
            }
        }
        for u in parsed.exclude_media_urls {
            if !aggregate.exclude_media_urls.contains(&u) {
                aggregate.exclude_media_urls.push(u);
            }
        }
        aggregate.extra_media.extend(parsed.extra_media);
        aggregate.extra_subtitles.extend(parsed.extra_subtitles);
    }

    (aggregate, diagnostics)
}

/// Run `on_resolve_url` across matching plugins; first valid non-null resolution wins.
pub fn run_resolve_url_pipeline(
    records: &[ResolvedPluginRecord],
    req: &PluginResolveUrlRequestDto,
    ctx: &PipelineContext,
) -> (PluginResolveUrlResultDto, Vec<PipelineDiagnostic>) {
    let mut result = PluginResolveUrlResultDto::default();
    let mut diagnostics = Vec::new();
    let Ok(req_val) = serde_json::to_value(req) else {
        return (result, diagnostics);
    };

    for rec in rank_candidates(records, &req.host, PluginCapability::ResolveUrl) {
        if let Some(mut parsed) = invoke_and_validate_hook::<PluginResolveUrlResponseDto>(
            rec,
            HookKind::ResolveUrl,
            &req_val,
            ctx,
            HookKind::ResolveUrl.timeout_ms(),
            &mut diagnostics,
            Some(&mut result.diagnostics),
        ) {
            parsed.resolved_by_plugin_id = Some(rec.package.id.clone());
            result.resolved = Some(parsed);
            return (result, diagnostics);
        }
    }
    (result, diagnostics)
}

/// Run `before_download` across matching plugins, chaining header patches and first-wins overrides.
pub fn run_before_download_pipeline(
    records: &[ResolvedPluginRecord],
    req: &PluginBeforeDownloadRequestDto,
    ctx: &PipelineContext,
) -> (PluginBeforeDownloadResponseDto, Vec<PipelineDiagnostic>) {
    let mut merged = PluginBeforeDownloadResponseDto::default();
    let mut diagnostics = Vec::new();
    let mut current_req = req.clone();

    for rec in rank_candidates(records, &req.host, PluginCapability::DownloadHooks) {
        let Ok(req_val) = serde_json::to_value(&current_req) else {
            continue;
        };
        let Some(parsed) = invoke_and_validate_hook::<PluginBeforeDownloadResponseDto>(
            rec,
            HookKind::BeforeDownload,
            &req_val,
            ctx,
            HookKind::BeforeDownload.timeout_ms(),
            &mut diagnostics,
            None,
        ) else {
            continue;
        };

        if merged.filename.is_none() {
            if let Some(name) = parsed.filename.filter(|s| !s.trim().is_empty()) {
                current_req.filename = name.clone();
                merged.filename = Some(name);
            }
        }
        if merged.category.is_none() {
            merged.category = parsed.category.filter(|s| !s.trim().is_empty());
        }
        if merged.subdirectory.is_none() {
            merged.subdirectory = parsed.subdirectory.filter(|s| !s.trim().is_empty());
        }
        for rm in parsed.remove_headers {
            current_req.headers.remove(&rm);
            if !merged.remove_headers.contains(&rm) {
                merged.remove_headers.push(rm);
            }
        }
        for (k, v) in parsed.headers_patch {
            current_req.headers.insert(k.clone(), v.clone());
            merged.headers_patch.insert(k, v);
        }
    }
    (merged, diagnostics)
}

/// Run `after_download` asynchronously across matching plugins; failures are isolated as diagnostics.
pub fn run_after_download_pipeline(
    records: &[ResolvedPluginRecord],
    req: &PluginAfterDownloadRequestDto,
    ctx: &PipelineContext,
) -> (Vec<PluginAfterDownloadResponseDto>, Vec<PipelineDiagnostic>) {
    let mut outputs = Vec::new();
    let mut diagnostics = Vec::new();
    let Ok(req_val) = serde_json::to_value(req) else {
        return (outputs, diagnostics);
    };

    let mut artifact_ctx = ctx.clone();
    if let Some(parent) = Path::new(&req.output_path).parent() {
        artifact_ctx.artifact_dirs.push(parent.to_path_buf());
    }

    for rec in rank_candidates(records, &req.host, PluginCapability::DownloadHooks) {
        if let Some(parsed) = invoke_and_validate_hook::<PluginAfterDownloadResponseDto>(
            rec,
            HookKind::AfterDownload,
            &req_val,
            &artifact_ctx,
            HookKind::AfterDownload.timeout_ms(),
            &mut diagnostics,
            None,
        ) {
            outputs.push(parsed);
        }
    }
    (outputs, diagnostics)
}
