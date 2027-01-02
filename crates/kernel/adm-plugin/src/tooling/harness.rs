use std::fs;
use std::path::{Path, PathBuf};

use adm_ipc::{
    CaptureEnrichRequestDto, PluginAfterDownloadRequestDto, PluginBeforeDownloadRequestDto,
    PluginResolveUrlRequestDto, PluginSourceKind, PluginSubtitleFetchRequestDto,
    PluginTransferCanHandleRequestDto,
};
use serde_json::Value;

use crate::discovery::load_package_from_dir;
use crate::permissions::PermissionGuard;
use crate::pipeline::{
    run_after_download_pipeline, run_before_download_pipeline, run_capture_enrich_pipeline,
    run_resolve_url_pipeline, PipelineContext, ResolvedPluginRecord,
};
use crate::pipeline_extensions::{run_subtitle_fetch_pipeline, run_transfer_can_handle_pipeline};
use crate::schema::merge_settings_defaults;
use crate::{PluginError, Result};

/// Result of running a single fixture case against a plugin package in the mock host harness.
#[derive(Debug, Clone)]
pub struct HarnessRunReport {
    pub plugin_id: String,
    pub hook: String,
    pub output: Value,
    pub diagnostics: Vec<String>,
}

/// Load a plugin directory in an isolated mock host context (no daemon required)
/// and replay a JSON fixture against the specified hook/extension point.
pub fn run_plugin_fixture(
    plugin_dir: &Path,
    hook: &str,
    fixture_path: &Path,
    settings_override: Option<Value>,
) -> Result<HarnessRunReport> {
    let pkg = load_package_from_dir(plugin_dir, PluginSourceKind::User);
    if let Some(err) = pkg.load_error {
        return Err(PluginError::InvalidPackage(err));
    }
    let manifest = pkg
        .manifest
        .as_ref()
        .ok_or_else(|| PluginError::InvalidPackage("Missing manifest".to_string()))?;

    let raw_fixture = fs::read_to_string(fixture_path).map_err(|e| {
        PluginError::InvalidPackage(format!(
            "Failed to read fixture '{}': {e}",
            fixture_path.display()
        ))
    })?;
    let fixture_val: Value = serde_json::from_str(&raw_fixture)?;

    let user_settings = settings_override.unwrap_or_else(|| Value::Object(serde_json::Map::new()));
    let effective_settings =
        merge_settings_defaults(manifest.settings_schema.as_ref(), &user_settings);

    let record = ResolvedPluginRecord {
        status: adm_ipc::PluginStatus::Active,
        enabled: true,
        needs_approval: false,
        approved_permissions: Some(manifest.permissions.normalized()),
        effective_settings,
        last_diagnostic: None,
        package: pkg.clone(),
    };

    let tmp_root = std::env::temp_dir().join(format!("adm-plugin-harness-{}", pkg.id));
    let _ = fs::create_dir_all(&tmp_root);
    let ctx = PipelineContext {
        data_root: tmp_root,
        artifact_dirs: Vec::new(),
        tool_runner: None,
    };

    let records = vec![record];
    let (output, diags) = match hook.trim().to_ascii_lowercase().as_str() {
        "capture" | "on_capture_enrich" => {
            let req: CaptureEnrichRequestDto = serde_json::from_value(fixture_val)?;
            let (resp, d) = run_capture_enrich_pipeline(&records, &req, &ctx);
            (serde_json::to_value(resp)?, d)
        }
        "resolve_url" | "on_resolve_url" => {
            let req: PluginResolveUrlRequestDto = serde_json::from_value(fixture_val)?;
            let (resp, d) = run_resolve_url_pipeline(&records, &req, &ctx);
            (serde_json::to_value(resp)?, d)
        }
        "before_download" => {
            let req: PluginBeforeDownloadRequestDto = serde_json::from_value(fixture_val)?;
            let (resp, d) = run_before_download_pipeline(&records, &req, &ctx);
            (serde_json::to_value(resp)?, d)
        }
        "after_download" => {
            let req: PluginAfterDownloadRequestDto = serde_json::from_value(fixture_val)?;
            let (resp, d) = run_after_download_pipeline(&records, &req, &ctx);
            (serde_json::to_value(resp)?, d)
        }
        "transfer_can_handle" | "can_handle_transfer" => {
            let req: PluginTransferCanHandleRequestDto = serde_json::from_value(fixture_val)?;
            let (resp, d) = run_transfer_can_handle_pipeline(&records, &req, &ctx);
            (serde_json::to_value(resp)?, d)
        }
        "subtitle_fetch" | "on_subtitle_fetch" => {
            let req: PluginSubtitleFetchRequestDto = serde_json::from_value(fixture_val)?;
            let (resp, d) = run_subtitle_fetch_pipeline(&records, &req, &ctx);
            (serde_json::to_value(resp)?, d)
        }
        other => {
            return Err(PluginError::InvalidPackage(format!(
                "Unsupported harness hook '{other}'. Expected: on_capture_enrich, on_resolve_url, before_download, after_download, can_handle_transfer, on_subtitle_fetch"
            )));
        }
    };

    let _guard_check = PermissionGuard {
        plugin_id: pkg.id.clone(),
        granted: Default::default(),
        data_root: PathBuf::from("."),
        plugin_data_dir: PathBuf::from("."),
        allowed_artifact_dirs: Vec::new(),
    };

    Ok(HarnessRunReport {
        plugin_id: pkg.id,
        hook: hook.to_string(),
        output,
        diagnostics: diags.into_iter().map(|d| d.message).collect(),
    })
}
