use jsonschema::{Draft, Validator};
use serde_json::Value;
use std::sync::OnceLock;

use crate::{PluginError, Result};

pub const MANIFEST_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/manifest.schema.json");
pub const CAPTURE_ENRICH_REQUEST_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/capture_enrich.request.schema.json");
pub const CAPTURE_ENRICH_RESPONSE_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/capture_enrich.response.schema.json");
pub const RESOLVE_URL_REQUEST_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/resolve_url.request.schema.json");
pub const RESOLVE_URL_RESPONSE_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/resolve_url.response.schema.json");
pub const BEFORE_DOWNLOAD_REQUEST_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/before_download.request.schema.json");
pub const BEFORE_DOWNLOAD_RESPONSE_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/before_download.response.schema.json");
pub const AFTER_DOWNLOAD_REQUEST_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/after_download.request.schema.json");
pub const AFTER_DOWNLOAD_RESPONSE_SCHEMA_JSON: &str =
    include_str!("../../../../schemas/plugin/after_download.response.schema.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookSchemaKind {
    CaptureEnrichRequest,
    CaptureEnrichResponse,
    ResolveUrlRequest,
    ResolveUrlResponse,
    BeforeDownloadRequest,
    BeforeDownloadResponse,
    AfterDownloadRequest,
    AfterDownloadResponse,
}

fn compile_draft202012_offline(schema_value: &Value) -> std::result::Result<Validator, String> {
    jsonschema::options()
        .with_draft(Draft::Draft202012)
        .build(schema_value)
        .map_err(|e| e.to_string())
}

fn compile_embedded(raw: &str) -> Validator {
    let val: Value = serde_json::from_str(raw).expect("embedded schema must be valid JSON");
    compile_draft202012_offline(&val).expect("embedded schema must compile under Draft 2020-12")
}

fn collect_errors(validator: &Validator, instance: &Value) -> Vec<String> {
    validator
        .iter_errors(instance)
        .map(|err| {
            let path = err.instance_path().to_string();
            if path.is_empty() {
                err.to_string()
            } else {
                format!("{path}: {err}")
            }
        })
        .collect()
}

/// Offline Draft 2020-12 validator suite backed by embedded canonical schemas.
pub struct SchemaSuite {
    manifest: Validator,
    capture_enrich_req: Validator,
    capture_enrich_res: Validator,
    resolve_url_req: Validator,
    resolve_url_res: Validator,
    before_download_req: Validator,
    before_download_res: Validator,
    after_download_req: Validator,
    after_download_res: Validator,
}

impl SchemaSuite {
    pub fn global() -> &'static Self {
        static SUITE: OnceLock<SchemaSuite> = OnceLock::new();
        SUITE.get_or_init(|| Self {
            manifest: compile_embedded(MANIFEST_SCHEMA_JSON),
            capture_enrich_req: compile_embedded(CAPTURE_ENRICH_REQUEST_SCHEMA_JSON),
            capture_enrich_res: compile_embedded(CAPTURE_ENRICH_RESPONSE_SCHEMA_JSON),
            resolve_url_req: compile_embedded(RESOLVE_URL_REQUEST_SCHEMA_JSON),
            resolve_url_res: compile_embedded(RESOLVE_URL_RESPONSE_SCHEMA_JSON),
            before_download_req: compile_embedded(BEFORE_DOWNLOAD_REQUEST_SCHEMA_JSON),
            before_download_res: compile_embedded(BEFORE_DOWNLOAD_RESPONSE_SCHEMA_JSON),
            after_download_req: compile_embedded(AFTER_DOWNLOAD_REQUEST_SCHEMA_JSON),
            after_download_res: compile_embedded(AFTER_DOWNLOAD_RESPONSE_SCHEMA_JSON),
        })
    }

    /// Validate a plugin manifest value against Draft 2020-12 `manifest.schema.json`
    /// and verify any embedded `settings_schema` also compiles as a valid Draft 2020-12 object schema.
    pub fn validate_manifest(&self, manifest: &Value) -> Result<()> {
        let mut errors = collect_errors(&self.manifest, manifest);
        if let Some(settings_schema) = manifest.get("settings_schema") {
            if let Err(err) = validate_settings_schema_definition(settings_schema) {
                errors.push(format!("/settings_schema: {err}"));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(PluginError::Validation(errors))
        }
    }

    /// Validate a hook request or response payload against its canonical Draft 2020-12 schema.
    pub fn validate_hook(&self, kind: HookSchemaKind, payload: &Value) -> Result<()> {
        let validator = match kind {
            HookSchemaKind::CaptureEnrichRequest => &self.capture_enrich_req,
            HookSchemaKind::CaptureEnrichResponse => &self.capture_enrich_res,
            HookSchemaKind::ResolveUrlRequest => &self.resolve_url_req,
            HookSchemaKind::ResolveUrlResponse => &self.resolve_url_res,
            HookSchemaKind::BeforeDownloadRequest => &self.before_download_req,
            HookSchemaKind::BeforeDownloadResponse => &self.before_download_res,
            HookSchemaKind::AfterDownloadRequest => &self.after_download_req,
            HookSchemaKind::AfterDownloadResponse => &self.after_download_res,
        };
        let errors = collect_errors(validator, payload);
        if errors.is_empty() {
            Ok(())
        } else {
            Err(PluginError::Validation(errors))
        }
    }
}

/// Check that a plugin's embedded `settings_schema` compiles offline under Draft 2020-12.
pub fn validate_settings_schema_definition(schema: &Value) -> std::result::Result<(), String> {
    let Some(obj) = schema.as_object() else {
        return Err("settings_schema must be a JSON object".to_string());
    };
    if let Some(ty) = obj.get("type").and_then(Value::as_str) {
        if ty != "object" {
            return Err("settings_schema top-level type must be \"object\"".to_string());
        }
    }
    compile_draft202012_offline(schema).map(|_| ())
}

/// Validate a user's settings JSON object against the plugin's Draft 2020-12 `settings_schema`.
pub fn validate_settings_value(settings_schema: Option<&Value>, value: &Value) -> Result<()> {
    if !value.is_object() {
        return Err(PluginError::Validation(vec![
            "settings must be a JSON object".to_string(),
        ]));
    }
    let Some(schema) = settings_schema else {
        return Ok(());
    };
    let validator = compile_draft202012_offline(schema)
        .map_err(|e| PluginError::Validation(vec![format!("invalid settings_schema: {e}")]))?;
    let errors = collect_errors(&validator, value);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(PluginError::Validation(errors))
    }
}

/// Populate default values declared on top-level `properties.*.default` of a Draft 2020-12 settings schema.
pub fn merge_settings_defaults(settings_schema: Option<&Value>, saved: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(props) = settings_schema
        .and_then(|s| s.get("properties"))
        .and_then(Value::as_object)
    {
        for (key, prop_schema) in props {
            if let Some(def) = prop_schema.get("default") {
                out.insert(key.clone(), def.clone());
            }
        }
    }
    if let Some(saved_obj) = saved.as_object() {
        for (key, val) in saved_obj {
            out.insert(key.clone(), val.clone());
        }
    }
    Value::Object(out)
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod schema_tests;
