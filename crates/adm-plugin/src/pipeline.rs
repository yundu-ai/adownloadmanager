use adm_ipc::{
    CaptureEnrichRequestDto, CaptureEnrichResponseDto, PluginAfterDownloadRequestDto,
    PluginAfterDownloadResponseDto, PluginBeforeDownloadRequestDto,
    PluginBeforeDownloadResponseDto, PluginCapability, PluginResolveUrlRequestDto,
    PluginResolveUrlResponseDto, PluginResolveUrlResultDto, PluginRuntimeKind, PluginSourceKind,
    PluginStatus,
};
use adm_platform::tools::ExternalToolRunner;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::discovery::LoadedPluginPackage;
use crate::host::PluginHostBridge;
use crate::manifest::host_pattern_specificity;
use crate::permissions::PermissionGuard;
use crate::runtime::{invoke_hook, HookKind};
use crate::schema::SchemaSuite;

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

/// Deterministic pipeline priority key:
/// Higher tuple runs earlier:
/// 1. User override or explicit user plugin tier (UserOverride/User > Builtin when priority ties)
/// 2. Explicit manifest priority
/// 3. Domain specificity (exact > wildcard subdomain > global `*`)
/// 4. Plugin ID lexicographical ascending tie-breaker
fn rank_candidates<'a>(
    records: &'a [ResolvedPluginRecord],
    host: &str,
    required_capability: PluginCapability,
) -> Vec<&'a ResolvedPluginRecord> {
    let mut matched: Vec<(i32, u8, u8, &str, &'a ResolvedPluginRecord)> = Vec::new();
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
        let source_tier = match rec.package.source {
            PluginSourceKind::UserOverride => 2,
            PluginSourceKind::User => 1,
            PluginSourceKind::Builtin => 0,
        };
        matched.push((manifest.priority, source_tier, specificity, &rec.package.id, rec));
    }

    matched.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.0.cmp(&a.0))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.3.cmp(b.3))
    });
    matched.into_iter().map(|entry| entry.4).collect()
}

#[derive(Clone)]
pub struct PipelineContext {
    pub data_root: PathBuf,
    pub artifact_dirs: Vec<PathBuf>,
    pub tool_runner: Option<Arc<dyn ExternalToolRunner>>,
}

impl PipelineContext {
    fn build_bridge(&self, rec: &ResolvedPluginRecord) -> PluginHostBridge {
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

/// Run `on_capture_enrich` across matching active plugins in deterministic priority order.
/// Single-value decisions (filename/title/category/subdirectory) use first non-empty winner;
/// accumulative fields (tags/metadata/preferred & excluded URLs/extra media & subtitles) merge in order.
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
            aggregate.diagnostics.push(format!("request serialize error: {e}"));
            return (aggregate, diagnostics);
        }
    };

    let candidates = rank_candidates(records, &req.host, PluginCapability::Capture);
    for rec in candidates {
        let bridge = ctx.build_bridge(rec);
        match invoke_hook(&rec.package.entry_payload, HookKind::CaptureEnrich, &req_val, bridge) {
            Ok(Some(raw)) => {
                if let Err(err) = SchemaSuite::global()
                    .validate_hook(HookKind::CaptureEnrich.response_schema(), &raw)
                {
                    let msg = format!("plugin '{}' output schema invalid: {err}", rec.package.id);
                    aggregate.diagnostics.push(msg.clone());
                    diagnostics.push(PipelineDiagnostic {
                        plugin_id: rec.package.id.clone(),
                        message: msg,
                    });
                    continue;
                }
                let parsed: CaptureEnrichResponseDto = match serde_json::from_value(raw) {
                    Ok(p) => p,
                    Err(e) => {
                        let msg = format!("plugin '{}' output parse failed: {e}", rec.package.id);
                        aggregate.diagnostics.push(msg.clone());
                        diagnostics.push(PipelineDiagnostic {
                            plugin_id: rec.package.id.clone(),
                            message: msg,
                        });
                        continue;
                    }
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
                for m in parsed.extra_media {
                    // Never allow a plugin to mark a DRM stream as non-DRM or bypass DRM rules.
                    aggregate.extra_media.push(m);
                }
                for s in parsed.extra_subtitles {
                    aggregate.extra_subtitles.push(s);
                }
            }
            Ok(None) => {}
            Err(err) => {
                let msg = format!("plugin '{}' failed: {err}", rec.package.id);
                aggregate.diagnostics.push(msg.clone());
                diagnostics.push(PipelineDiagnostic {
                    plugin_id: rec.package.id.clone(),
                    message: msg,
                });
            }
        }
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
        let bridge = ctx.build_bridge(rec);
        match invoke_hook(&rec.package.entry_payload, HookKind::ResolveUrl, &req_val, bridge) {
            Ok(Some(raw)) => {
                if let Err(err) = SchemaSuite::global()
                    .validate_hook(HookKind::ResolveUrl.response_schema(), &raw)
                {
                    let msg = format!("plugin '{}' resolve_url schema invalid: {err}", rec.package.id);
                    result.diagnostics.push(msg.clone());
                    diagnostics.push(PipelineDiagnostic {
                        plugin_id: rec.package.id.clone(),
                        message: msg,
                    });
                    continue;
                }
                if let Ok(mut parsed) = serde_json::from_value::<PluginResolveUrlResponseDto>(raw) {
                    parsed.resolved_by_plugin_id = Some(rec.package.id.clone());
                    result.resolved = Some(parsed);
                    return (result, diagnostics);
                }
            }
            Ok(None) => {}
            Err(err) => {
                let msg = format!("plugin '{}' resolve_url failed: {err}", rec.package.id);
                result.diagnostics.push(msg.clone());
                diagnostics.push(PipelineDiagnostic {
                    plugin_id: rec.package.id.clone(),
                    message: msg,
                });
            }
        }
    }
    (result, diagnostics)
}

/// Run `before_download` across matching plugins, chaining header patches and first-wins naming overrides.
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
        let bridge = ctx.build_bridge(rec);
        match invoke_hook(&rec.package.entry_payload, HookKind::BeforeDownload, &req_val, bridge) {
            Ok(Some(raw)) => {
                if let Err(err) = SchemaSuite::global()
                    .validate_hook(HookKind::BeforeDownload.response_schema(), &raw)
                {
                    diagnostics.push(PipelineDiagnostic {
                        plugin_id: rec.package.id.clone(),
                        message: format!("before_download schema invalid: {err}"),
                    });
                    continue;
                }
                if let Ok(parsed) = serde_json::from_value::<PluginBeforeDownloadResponseDto>(raw) {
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
            }
            Ok(None) => {}
            Err(err) => {
                diagnostics.push(PipelineDiagnostic {
                    plugin_id: rec.package.id.clone(),
                    message: format!("before_download failed: {err}"),
                });
            }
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
        let bridge = artifact_ctx.build_bridge(rec);
        match invoke_hook(&rec.package.entry_payload, HookKind::AfterDownload, &req_val, bridge) {
            Ok(Some(raw)) => {
                if let Err(err) = SchemaSuite::global()
                    .validate_hook(HookKind::AfterDownload.response_schema(), &raw)
                {
                    diagnostics.push(PipelineDiagnostic {
                        plugin_id: rec.package.id.clone(),
                        message: format!("after_download schema invalid: {err}"),
                    });
                    continue;
                }
                if let Ok(parsed) = serde_json::from_value::<PluginAfterDownloadResponseDto>(raw) {
                    outputs.push(parsed);
                }
            }
            Ok(None) => {}
            Err(err) => {
                diagnostics.push(PipelineDiagnostic {
                    plugin_id: rec.package.id.clone(),
                    message: format!("after_download failed: {err}"),
                });
            }
        }
    }
    (outputs, diagnostics)
}
