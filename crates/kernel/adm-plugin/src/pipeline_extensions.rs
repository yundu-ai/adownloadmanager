use adm_ipc::{
    PluginCapability, PluginSubtitleFetchRequestDto, PluginSubtitleFetchResponseDto,
    PluginTransferCanHandleRequestDto, PluginTransferCanHandleResponseDto,
    PluginTransferExecuteRequestDto, PluginTransferExecuteResponseDto, PluginTransferProgressDto,
};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::discovery::EntryPayload;
use crate::pipeline::{rank_candidates, PipelineContext, PipelineDiagnostic, ResolvedPluginRecord};
use crate::runtime::js::invoke_js_named_fn;
use crate::runtime::sidecar::{
    invoke_sidecar_subtitle_fetch, invoke_sidecar_transfer_can_handle,
    invoke_sidecar_transfer_execute,
};
use crate::{PluginError, Result};

const TRANSFER_PROBE_TIMEOUT_MS: u64 = 500;
const TRANSFER_PROBE_LOOP_LIMIT: u64 = 100_000;
const SUBTITLE_FETCH_TIMEOUT_MS: u64 = 15_000;
const SUBTITLE_FETCH_LOOP_LIMIT: u64 = 1_000_000;

/// Probe active `transfer_executor` plugins in priority order to find the first plugin
/// claiming ownership of `req.url`.
pub fn run_transfer_can_handle_pipeline(
    records: &[ResolvedPluginRecord],
    req: &PluginTransferCanHandleRequestDto,
    ctx: &PipelineContext,
) -> (
    Option<(String, PluginTransferCanHandleResponseDto)>,
    Vec<PipelineDiagnostic>,
) {
    let mut diagnostics = Vec::new();
    let candidates = rank_candidates(records, &req.host, PluginCapability::TransferExecutor);
    for rec in candidates {
        let res = match &rec.package.entry_payload {
            EntryPayload::JsSource(src) => {
                let Ok(req_val) = serde_json::to_value(req) else {
                    continue;
                };
                let bridge = ctx.build_bridge(rec);
                match invoke_js_named_fn(
                    src,
                    "can_handle_transfer",
                    TRANSFER_PROBE_LOOP_LIMIT,
                    &req_val,
                    bridge,
                    TRANSFER_PROBE_TIMEOUT_MS,
                ) {
                    Ok(Some(val)) => serde_json::from_value::<PluginTransferCanHandleResponseDto>(val)
                        .map_err(|e| PluginError::Runtime(e.to_string())),
                    Ok(None) => Ok(PluginTransferCanHandleResponseDto {
                        can_handle: false,
                        mode: None,
                        reason: None,
                    }),
                    Err(e) => Err(e),
                }
            }
            EntryPayload::Sidecar(spec) => {
                invoke_sidecar_transfer_can_handle(spec, req, TRANSFER_PROBE_TIMEOUT_MS)
            }
            _ => continue,
        };
        match res {
            Ok(resp) if resp.can_handle => {
                return (Some((rec.package.id.clone(), resp)), diagnostics);
            }
            Ok(_) => {}
            Err(err) => {
                diagnostics.push(PipelineDiagnostic {
                    plugin_id: rec.package.id.clone(),
                    message: format!("plugin '{}' can_handle_transfer failed: {err}", rec.package.id),
                });
            }
        }
    }
    (None, diagnostics)
}

/// Execute a managed download transfer on a specific Sidecar `transfer_executor` plugin.
pub fn execute_sidecar_transfer<F>(
    records: &[ResolvedPluginRecord],
    plugin_id: &str,
    req: &PluginTransferExecuteRequestDto,
    cancel_flag: Arc<AtomicBool>,
    on_progress: F,
    timeout_ms: u64,
) -> Result<PluginTransferExecuteResponseDto>
where
    F: FnMut(PluginTransferProgressDto),
{
    let rec = records
        .iter()
        .find(|r| r.package.id == plugin_id)
        .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))?;
    match &rec.package.entry_payload {
        EntryPayload::Sidecar(spec) => {
            let mut out =
                invoke_sidecar_transfer_execute(spec, req, cancel_flag, on_progress, timeout_ms)?;
            if out.executor_plugin_id.is_none() {
                out.executor_plugin_id = Some(plugin_id.to_string());
            }
            Ok(out)
        }
        _ => Err(PluginError::Runtime(format!(
            "Plugin '{plugin_id}' is not a Sidecar streaming executor"
        ))),
    }
}

/// Query active `subtitle_provider` plugins in priority order for subtitle tracks or provider routing.
pub fn run_subtitle_fetch_pipeline(
    records: &[ResolvedPluginRecord],
    req: &PluginSubtitleFetchRequestDto,
    ctx: &PipelineContext,
) -> (
    Option<(String, PluginSubtitleFetchResponseDto)>,
    Vec<PipelineDiagnostic>,
) {
    let mut diagnostics = Vec::new();
    let candidates = rank_candidates(records, &req.host, PluginCapability::SubtitleProvider);
    for rec in candidates {
        let res = match &rec.package.entry_payload {
            EntryPayload::JsSource(src) => {
                let Ok(req_val) = serde_json::to_value(req) else {
                    continue;
                };
                let bridge = ctx.build_bridge(rec);
                match invoke_js_named_fn(
                    src,
                    "on_subtitle_fetch",
                    SUBTITLE_FETCH_LOOP_LIMIT,
                    &req_val,
                    bridge,
                    SUBTITLE_FETCH_TIMEOUT_MS,
                ) {
                    Ok(Some(val)) => serde_json::from_value::<PluginSubtitleFetchResponseDto>(val)
                        .map_err(|e| PluginError::Runtime(e.to_string())),
                    Ok(None) => continue,
                    Err(e) => Err(e),
                }
            }
            EntryPayload::Sidecar(spec) => {
                invoke_sidecar_subtitle_fetch(spec, req, SUBTITLE_FETCH_TIMEOUT_MS)
            }
            _ => continue,
        };
        match res {
            Ok(resp) if !resp.tracks.is_empty() || resp.provider_name.is_some() => {
                return (Some((rec.package.id.clone(), resp)), diagnostics);
            }
            Ok(_) => {}
            Err(err) => {
                diagnostics.push(PipelineDiagnostic {
                    plugin_id: rec.package.id.clone(),
                    message: format!("plugin '{}' on_subtitle_fetch failed: {err}", rec.package.id),
                });
            }
        }
    }
    (None, diagnostics)
}
